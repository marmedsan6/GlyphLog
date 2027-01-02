//! «¿Echas algo en falta?»: recibir los mensajes y el buzón donde los lee quien administra.
//!
//! El permiso del buzón se comprueba aquí, en cada operación: la web esconde el enlace, pero no
//! es quien decide.

use std::collections::HashMap;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    auth_repository,
    entry_form::EntryForm,
    error::ApiError,
    feedback_repository,
    image_upload::{self, Purpose},
    rate_limit::{RateLimiter, Route},
};

/// Por persona en 24 horas. Se cuenta en la base de datos: reiniciar la API no lo pone a cero.
const DAILY_LIMIT: i64 = 10;
const MAX_MESSAGE: usize = 2000;
const MAX_PAGE: usize = 300;
const MAX_USER_AGENT: usize = 400;
const MAX_VERSION: usize = 40;
const MAX_SCREENSHOT: usize = 5 * 1024 * 1024;
/// El buzón se vacía con «Hecho»: al hacerlo entran los siguientes.
const INBOX_SIZE: i64 = 100;

const MESSAGE_MISSING: ApiError = ApiError::Missing("Ese mensaje no existe");

#[derive(utoipa::ToSchema, Serialize, sqlx::Type, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "varchar", rename_all = "lowercase")]
pub(crate) enum FeedbackKind {
    /// Me falta algo.
    Missing,
    /// Algo falla.
    Bug,
    /// Otra cosa.
    Other,
}

impl FeedbackKind {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "missing" => Some(Self::Missing),
            "bug" => Some(Self::Bug),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Message {
    pub(crate) kind: FeedbackKind,
    pub(crate) text: String,
    pub(crate) contact_allowed: bool,
    pub(crate) page: Option<String>,
    pub(crate) user_agent: Option<String>,
    pub(crate) app_version: Option<String>,
}

impl Message {
    fn parse(fields: &HashMap<String, String>, user_agent: Option<&str>) -> Result<Self, ApiError> {
        let invalid = |detail: &str| ApiError::Invalid(detail.into());
        let field = |name: &str| fields.get(name).map_or("", |value| value.trim());
        let kind = FeedbackKind::parse(field("kind"))
            .ok_or_else(|| invalid("Elige qué quieres contarnos: missing, bug u other."))?;
        // Un formulario manda cada salto de línea como dos caracteres.
        let text = field("message").replace("\r\n", "\n");
        if text.is_empty() {
            return Err(invalid("Escribe algo antes de enviarlo."));
        }
        if text.chars().count() > MAX_MESSAGE {
            return Err(ApiError::Invalid(format!(
                "El mensaje no puede superar los {MAX_MESSAGE} caracteres."
            )));
        }
        let contact_allowed = match field("contact_allowed") {
            "true" => true,
            "" | "false" => false,
            _ => return Err(invalid("El permiso para escribirte debe ser true o false.")),
        };
        // Solo «Algo falla» dice en la web que manda estos datos.
        let context = |value: &str, max: usize| {
            (kind == FeedbackKind::Bug && !value.is_empty())
                .then(|| value.chars().take(max).collect::<String>())
        };
        Ok(Self {
            kind,
            text,
            contact_allowed,
            page: context(field("page"), MAX_PAGE),
            user_agent: context(user_agent.unwrap_or_default(), MAX_USER_AGENT),
            app_version: context(field("app_version"), MAX_VERSION),
        })
    }
}

#[derive(utoipa::ToSchema, Serialize, sqlx::FromRow)]
pub(crate) struct InboxItem {
    pub(crate) id: Uuid,
    pub(crate) kind: FeedbackKind,
    pub(crate) message: String,
    #[schema(required)]
    pub(crate) username: Option<String>,
    /// Solo si la persona dio permiso para escribirle.
    #[schema(required)]
    pub(crate) email: Option<String>,
    #[schema(required)]
    pub(crate) page: Option<String>,
    #[schema(required)]
    pub(crate) user_agent: Option<String>,
    #[schema(required)]
    pub(crate) app_version: Option<String>,
    pub(crate) has_screenshot: bool,
    pub(crate) created_at: DateTime<Utc>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Inbox {
    items: Vec<InboxItem>,
    reports: Vec<crate::community::InboxReport>,
    forum_reports: Vec<crate::forum::ForumInboxReport>,
    suspended: Vec<crate::community::SuspendedAccount>,
}

pub(crate) async fn send(
    pool: &PgPool,
    jwt: &JwtVerifier,
    uploads: &RateLimiter,
    token: &str,
    mut form: EntryForm,
    user_agent: Option<&str>,
) -> Result<(), ApiError> {
    // La conexión vuelve al pool antes de procesar la captura: codificar tarda segundos.
    let user = {
        let mut db = pool.acquire().await?;
        let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
        check_limit(&mut db, user).await?;
        user
    };
    let message = Message::parse(&form.fields, user_agent)?;
    let screenshot = match form.take_file()? {
        None => None,
        Some(_) if message.kind != FeedbackKind::Bug => {
            return Err(ApiError::Invalid(
                "La captura solo se puede enviar con «Algo falla».".into(),
            ));
        }
        Some(content) => {
            uploads.check_user(Route::Feedback, user)?;
            Some(image_upload::encode(content, MAX_SCREENSHOT, Purpose::Cover).await?)
        }
    };
    let mut tx = pool.begin().await?;
    // La sesión pudo cerrarse mientras se codificaba. Con la fila bloqueada, dos envíos a la
    // vez no pasan los dos con el último hueco del límite.
    auth::authenticate_jwt(&mut tx, jwt, token).await?;
    auth_repository::lock_user(&mut tx, user).await?;
    check_limit(&mut tx, user).await?;
    feedback_repository::insert(&mut tx, user, &message, screenshot.as_deref()).await?;
    tx.commit().await?;
    Ok(())
}

async fn check_limit(db: &mut PgConnection, user: Uuid) -> Result<(), ApiError> {
    if feedback_repository::sent_last_day(db, user).await? >= DAILY_LIMIT {
        return Err(ApiError::Provider(
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "Has llegado al límite de {DAILY_LIMIT} mensajes en 24 horas. Vuelve a intentarlo mañana."
            ),
        ));
    }
    Ok(())
}

/// Quién puede abrir el buzón. Sin cuenta configurada, nadie.
#[derive(Clone, Copy)]
pub(crate) struct Admin(pub(crate) Option<Uuid>);

impl Admin {
    pub(crate) fn is(self, user: Uuid) -> bool {
        self.0 == Some(user)
    }

    pub(crate) async fn authenticate(
        self,
        db: &mut PgConnection,
        jwt: &JwtVerifier,
        token: &str,
    ) -> Result<Uuid, ApiError> {
        let user = auth::authenticate_jwt(db, jwt, token).await?;
        if self.is(user) {
            Ok(user)
        } else {
            Err(ApiError::Forbidden(
                "El buzón solo lo puede ver quien administra GlyphLog",
            ))
        }
    }
}

pub(crate) async fn inbox(
    pool: &PgPool,
    jwt: &JwtVerifier,
    admin: Admin,
    token: &str,
) -> Result<Inbox, ApiError> {
    let mut db = pool.acquire().await?;
    let user = admin.authenticate(&mut db, jwt, token).await?;
    let items = feedback_repository::pending(&mut db, INBOX_SIZE).await?;
    Ok(Inbox {
        items,
        reports: crate::moderation_repository::reports(&mut db, user).await?,
        forum_reports: crate::moderation_repository::forum_reports(&mut db).await?,
        suspended: crate::moderation_repository::suspended(&mut db).await?,
    })
}

pub(crate) async fn screenshot(
    pool: &PgPool,
    jwt: &JwtVerifier,
    admin: Admin,
    token: &str,
    id: Result<Uuid, ApiError>,
) -> Result<Vec<u8>, ApiError> {
    let mut db = pool.acquire().await?;
    admin.authenticate(&mut db, jwt, token).await?;
    feedback_repository::screenshot(&mut db, id?)
        .await?
        .ok_or(ApiError::Missing("Ese mensaje no tiene captura"))
}

pub(crate) async fn mark_done(
    pool: &PgPool,
    jwt: &JwtVerifier,
    admin: Admin,
    token: &str,
    id: Result<Uuid, ApiError>,
) -> Result<(), ApiError> {
    let mut db = pool.acquire().await?;
    admin.authenticate(&mut db, jwt, token).await?;
    if feedback_repository::mark_done(&mut db, id?).await? {
        Ok(())
    } else {
        Err(MESSAGE_MISSING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(fields: &[(&str, &str)]) -> Result<Message, ApiError> {
        let fields = fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Message::parse(&fields, Some("Firefox"))
    }

    #[test]
    fn solo_un_fallo_lleva_pagina_navegador_y_version() {
        let sent = |kind| {
            parse(&[
                ("kind", kind),
                ("message", "  hola\r\nadiós "),
                ("contact_allowed", "true"),
                ("page", "/collection"),
                ("app_version", "2027-01-01"),
            ])
            .unwrap()
        };
        let bug = sent("bug");
        assert_eq!(bug.text, "hola\nadiós");
        assert!(bug.contact_allowed);
        assert_eq!(bug.page.as_deref(), Some("/collection"));
        assert_eq!(bug.user_agent.as_deref(), Some("Firefox"));
        assert_eq!(bug.app_version.as_deref(), Some("2027-01-01"));
        for kind in ["missing", "other"] {
            let message = sent(kind);
            assert_eq!(
                (message.page, message.user_agent, message.app_version),
                (None, None, None)
            );
        }
    }

    #[test]
    fn el_mensaje_se_valida_y_lo_demas_se_recorta() {
        let long = "ñ".repeat(MAX_MESSAGE);
        let page = "/".repeat(MAX_PAGE + 50);
        let message = parse(&[("kind", "bug"), ("message", &long), ("page", &page)]).unwrap();
        assert!(!message.contact_allowed, "sin la casilla no hay permiso");
        assert_eq!(message.page.unwrap().len(), MAX_PAGE);
        let too_long = format!("{long}ñ");
        for fields in [
            &[("kind", "denuncia"), ("message", "hola")][..],
            &[("message", "hola")],
            &[("kind", "bug"), ("message", " \n ")],
            &[("kind", "bug")],
            &[("kind", "bug"), ("message", &too_long)],
            &[
                ("kind", "bug"),
                ("message", "hola"),
                ("contact_allowed", "sí"),
            ],
        ] {
            assert!(matches!(parse(fields), Err(ApiError::Invalid(_))));
        }
    }
}
