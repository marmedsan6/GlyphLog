//! Sesiones web: token de refresco en cookie, rotación y detección de reutilización.
//!
//! Cómo funciona (etapa 4, RF-5 de SPEC-app-movil.md):
//!
//! 1. Al entrar, el servidor crea una sesión y devuelve el token de refresco en
//!    una cookie `HttpOnly`. El token en claro no se guarda: en la tabla queda su
//!    SHA-256. El token de acceso sigue siendo un JWT corto y viaja aparte.
//! 2. Cuando el corto caduca, la web llama a `/auth/refresh`. El servidor marca
//!    la fila como rotada, emite otro token en la misma familia (`family_id`) y
//!    alarga la caducidad. Así la sesión dura 90 días desde el último uso.
//! 3. Si llega un token que ya se había rotado, es que alguien lo reutiliza: se
//!    cierra la familia entera. Pasada una ventana de gracia de un minuto,
//!    porque dos pestañas que renuevan a la vez no son un robo (EC-2).

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    auth_repository,
    error::ApiError,
    session_repository::{self, SessionRow},
};

pub(crate) struct SessionConfig {
    /// La cookie lleva `Secure`. Se apaga solo en desarrollo sobre http.
    pub(crate) cookie_secure: bool,
    /// Días que dura la sesión desde el último uso.
    pub(crate) ttl_days: i64,
    /// Segundos en los que reutilizar un token recién rotado no es un robo: dos
    /// pestañas que renuevan a la vez no deben cerrar la sesión (EC-2). Se cuenta
    /// desde la rotación, y una pestaña en segundo plano puede tardar en
    /// despertar, así que la ventana es de un minuto y no de unos segundos.
    pub(crate) reuse_grace_seconds: i64,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            cookie_secure: true,
            ttl_days: 90,
            reuse_grace_seconds: 60,
        }
    }
}

#[derive(Clone)]
pub(crate) struct SessionService {
    cookie_secure: bool,
    ttl: TimeDelta,
    grace: TimeDelta,
}

/// Una sesión abierta o renovada: el token de refresco, de quién es y qué sesión es.
pub(crate) struct Opened {
    pub(crate) token: String,
    pub(crate) user_id: Uuid,
    pub(crate) session_id: Uuid,
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = SessionListResponse)]
pub(crate) struct SessionList {
    sessions: Vec<SessionResponse>,
}

#[derive(utoipa::ToSchema, Serialize)]
struct SessionResponse {
    id: Uuid,
    /// Cabecera `User-Agent` del navegador, tal como llegó.
    #[schema(required)]
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
    last_used_at: DateTime<Utc>,
    /// Es la sesión que hace la petición.
    current: bool,
}

impl SessionService {
    pub(crate) fn new(config: SessionConfig) -> Self {
        Self {
            cookie_secure: config.cookie_secure,
            ttl: TimeDelta::days(config.ttl_days.max(1)),
            grace: TimeDelta::seconds(config.reuse_grace_seconds.max(0)),
        }
    }

    pub(crate) fn cookie_secure(&self) -> bool {
        self.cookie_secure
    }

    pub(crate) fn max_age(&self) -> i64 {
        self.ttl.num_seconds()
    }

    /// Abre una sesión nueva y devuelve el token de refresco en claro. `password` es el
    /// hash con el que se ha entrado: si cambió mientras tanto, no se abre.
    pub(crate) async fn start(
        &self,
        pool: &PgPool,
        user_id: Uuid,
        password: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<Opened, ApiError> {
        let now = Utc::now();
        let token = refresh_token()?;
        let id = Uuid::new_v4();
        let opened = session_repository::insert(
            &mut *pool.acquire().await?,
            id,
            user_id,
            id,
            &hash_token(&token),
            now + self.ttl,
            user_agent,
            password,
        )
        .await?;
        if !opened {
            return Err(ApiError::Unauthorized(
                "Los datos de acceso acaban de cambiar. Vuelve a entrar.",
            ));
        }
        Ok(Opened {
            token,
            user_id,
            session_id: id,
        })
    }

    /// Renueva la sesión a partir del token que llega en la cookie.
    pub(crate) async fn rotate(
        &self,
        pool: &PgPool,
        presented: &str,
        user_agent: Option<&str>,
    ) -> Result<Opened, ApiError> {
        let now = Utc::now();
        let hash = hash_token(presented);
        let row = session_repository::by_hash(pool, &hash)
            .await?
            .ok_or(expired_session())?;

        if row.revoked_at.is_some() {
            return Err(expired_session());
        }
        // Caducar no es robar: la señal de robo es `rotated_at` y la mira
        // `replay`. Aquí solo se rechaza, porque cada fila guarda la caducidad
        // que tenía al crearse: una pestaña congelada con un token viejo no
        // debe tumbar la sesión buena de la misma familia.
        if row.expires_at <= now {
            return Err(expired_session());
        }
        if let Some(rotated_at) = row.rotated_at {
            return self.replay(pool, &row, rotated_at, now, user_agent).await;
        }

        // Solo quien consigue marcar la rotación se queda con el relevo: dos
        // pestañas a la vez no abren dos cadenas distintas. El token nuevo se
        // guarda en la misma sentencia, así que no hay hueco entre marcar y
        // insertar.
        let token = refresh_token()?;
        let mut tx = pool.begin().await?;
        if !session_repository::hold_user(&mut tx, row.user_id).await? {
            return Err(expired_session());
        }
        let rotated = session_repository::rotate(
            &mut tx,
            row.id,
            &hash,
            Uuid::new_v4(),
            &hash_token(&token),
            now + self.ttl,
            now,
            user_agent,
        )
        .await?;
        tx.commit().await?;
        if !rotated {
            let again = session_repository::by_hash(pool, &hash)
                .await?
                .ok_or(expired_session())?;
            return match again.rotated_at {
                Some(rotated_at) => self.replay(pool, &again, rotated_at, now, user_agent).await,
                None => Err(expired_session()),
            };
        }

        Ok(Opened {
            token,
            user_id: row.user_id,
            session_id: row.family_id,
        })
    }

    /// Cierra la sesión del token presentado. Repetirlo no es un error.
    pub(crate) async fn end(&self, pool: &PgPool, presented: &str) -> Result<(), ApiError> {
        if let Some(row) = session_repository::by_hash(pool, &hash_token(presented)).await? {
            close(pool, row.user_id, row.family_id).await?;
        }
        Ok(())
    }

    /// Llega un token ya rotado. Dentro de la ventana de gracia se reparte otro
    /// sin romper nada; fuera de ella se cierra la familia entera.
    async fn replay(
        &self,
        pool: &PgPool,
        used: &SessionRow,
        rotated_at: DateTime<Utc>,
        now: DateTime<Utc>,
        user_agent: Option<&str>,
    ) -> Result<Opened, ApiError> {
        if now - rotated_at > self.grace {
            close(pool, used.user_id, used.family_id).await?;
            return Err(ApiError::Unauthorized(
                "La sesión se cerró por seguridad. Vuelve a entrar.",
            ));
        }
        // Bloquear, mirar e insertar en la misma transacción: si no, alguien podría cerrar
        // la sesión justo después de mirarla y el token nuevo nacería ya fuera de control.
        let mut tx = pool.begin().await?;
        if !session_repository::hold_user(&mut tx, used.user_id).await? {
            return Err(expired_session());
        }
        session_repository::alive_in_family(&mut tx, used.family_id)
            .await?
            .ok_or(expired_session())?;
        let token = refresh_token()?;
        session_repository::insert(
            &mut tx,
            Uuid::new_v4(),
            used.user_id,
            used.family_id,
            &hash_token(&token),
            now + self.ttl,
            user_agent,
            None,
        )
        .await?;
        tx.commit().await?;
        Ok(Opened {
            token,
            user_id: used.user_id,
            session_id: used.family_id,
        })
    }
}

/// Cierra una sesión. `false` si no es de esa persona o ya estaba cerrada.
async fn close(pool: &PgPool, user: Uuid, session: Uuid) -> Result<bool, ApiError> {
    let mut tx = pool.begin().await?;
    auth_repository::lock_user(&mut tx, user).await?;
    let closed = session_repository::revoke_family(&mut tx, user, session).await?;
    tx.commit().await?;
    Ok(closed)
}

pub(crate) async fn list(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<SessionList, ApiError> {
    let mut db = pool.acquire().await?;
    let asking = auth::authenticate_session(&mut db, jwt, token).await?;
    let sessions = session_repository::open_sessions(&mut db, asking.user_id)
        .await?
        .into_iter()
        .map(|session| SessionResponse {
            current: Some(session.id) == asking.session_id,
            id: session.id,
            user_agent: session.user_agent,
            created_at: session.created_at,
            last_used_at: session.last_used_at,
        })
        .collect();
    Ok(SessionList { sessions })
}

/// Cierra a distancia una sesión propia (RF-6).
pub(crate) async fn revoke(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    session: Result<Uuid, ApiError>,
) -> Result<(), ApiError> {
    let user = auth::authenticate_jwt(&mut *pool.acquire().await?, jwt, token).await?;
    if close(pool, user, session?).await? {
        Ok(())
    } else {
        Err(ApiError::Missing("Sesión no encontrada"))
    }
}

/// Borra a diario lo que ya no sirve.
///
/// Cada renovación deja una fila rotada atrás; sin esto la tabla crecería para
/// siempre. Se guardan 120 días por si hay que mirar algo antes de borrarlo.
pub async fn run_cleanup(pool: PgPool) {
    let cadence = std::time::Duration::from_secs(24 * 60 * 60);
    loop {
        let cutoff = Utc::now() - TimeDelta::days(120);
        if let Err(error) = session_repository::purge(&pool, cutoff).await {
            eprintln!("No se pudieron limpiar las sesiones caducadas: {error}");
        }
        tokio::time::sleep(cadence).await;
    }
}

fn expired_session() -> ApiError {
    ApiError::Unauthorized("La sesión ha caducado. Vuelve a entrar.")
}

fn refresh_token() -> Result<String, ApiError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| ApiError::Internal)?;
    Ok(format!("rt_{}", hex::encode(bytes)))
}

fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
