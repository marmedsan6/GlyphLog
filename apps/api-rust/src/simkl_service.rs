use crate::{
    catalog_clients::AniListClient,
    entry_repository::{EntryStatus, EntryType},
    error::ApiError,
    external_search::{ExternalSearchService, setting},
    simkl_repository as db,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use reqwest::{Client, StatusCode, Url};
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use utoipa::ToSchema;
use uuid::Uuid;

#[path = "simkl_import.rs"]
mod import;
#[path = "simkl_send.rs"]
mod send;
pub(crate) use import::*;
pub use send::run_simkl;
#[cfg(test)]
#[path = "simkl_tests.rs"]
mod tests;

type Result<T> = std::result::Result<T, ApiError>;
const CONNECT: ApiError = ApiError::Conflict("Vuelve a conectar tu cuenta de Simkl.");
const INVALID: ApiError =
    ApiError::BadRequest("La autorización de Simkl no es válida o ha caducado.");
fn upstream() -> ApiError {
    ApiError::Provider(
        StatusCode::BAD_GATEWAY,
        "No se pudo completar la petición a Simkl.".into(),
    )
}

#[derive(Default, Serialize, ToSchema, sqlx::FromRow)]
pub(crate) struct SimklStatus {
    available: bool,
    connected: bool,
    can_write: bool,
    send_changes: bool,
    needs_reconnect: bool,
    #[schema(required)]
    connected_at: Option<DateTime<Utc>>,
    #[schema(required)]
    last_import_at: Option<DateTime<Utc>>,
    /// Obras cuyo último cambio no se ha podido copiar entero a Simkl.
    unsent: i64,
}
#[derive(Serialize, ToSchema)]
pub(crate) struct SimklAuthorizeResponse {
    authorize_url: String,
}
#[derive(Deserialize, ToSchema)]
pub(crate) struct SimklCallback {
    code: String,
    state: String,
    iss: String,
}
#[derive(Deserialize, ToSchema)]
pub(crate) struct SimklSettings {
    send_changes: bool,
}
#[derive(Serialize, Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    expires_in: i32,
    scope: Option<String>,
}
impl Tokens {
    /// Vacío si la respuesta no trae el alcance: entonces no ha cambiado.
    fn writable(&self) -> Option<bool> {
        let scope = self.scope.as_ref()?;
        Some(
            scope
                .split_ascii_whitespace()
                .any(|part| part == "media:write"),
        )
    }
}

pub(crate) struct Simkl {
    http: Client,
    base: String,
    authorize: Url,
    client: String,
    secret: String,
    redirect: String,
    key: LessSafeKey,
    anilist: AniListClient,
    /// Series y películas: aquí se guardan con el id de Trakt.
    catalog: Arc<ExternalSearchService>,
    lookups: Lookups,
}
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| ApiError::Internal)?;
    Ok(bytes)
}
impl Simkl {
    pub(crate) fn from_env(catalog: Arc<ExternalSearchService>) -> Option<Self> {
        let raw = setting("SIMKL_TOKEN_KEY", "");
        if raw.is_empty() {
            return None;
        }
        let mut bytes = [0; 32];
        if hex::decode_to_slice(raw, &mut bytes).is_err() {
            eprintln!(
                "SIMKL_TOKEN_KEY debe contener 64 caracteres hexadecimales. Integración desactivada."
            );
            return None;
        }
        let client = setting("SIMKL_CLIENT_ID", "");
        let redirect = setting("SIMKL_REDIRECT_URI", "");
        if client.trim().is_empty() || Url::parse(&redirect).is_err() {
            return None;
        }
        let authorize = setting("SIMKL_AUTHORIZE_URL", "");
        Some(Self {
            http: Client::builder()
                .user_agent("GlyphLog/1.0")
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .build()
                .ok()?,
            base: setting("SIMKL_BASE_URL", "https://api.simkl.com")
                .trim_end_matches('/')
                .into(),
            authorize: Url::parse(if authorize.is_empty() {
                "https://simkl.com/oauth2/authorize"
            } else {
                &authorize
            })
            .ok()?,
            client,
            redirect,
            secret: setting("SIMKL_CLIENT_SECRET", ""),
            key: LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, &bytes).ok()?),
            anilist: AniListClient {
                url: setting("ANILIST_BASE_URL", "https://graphql.anilist.co"),
                limited_until: Default::default(),
            },
            catalog,
            lookups: Lookups::default(),
        })
    }
    fn seal(&self, user: Uuid, mut data: Vec<u8>) -> Result<Vec<u8>> {
        let nonce = random()?;
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(user.as_bytes()),
                &mut data,
            )
            .map_err(|_| ApiError::Internal)?;
        data.extend(nonce);
        Ok(data)
    }
    fn open(&self, user: Uuid, mut data: Vec<u8>) -> Result<Vec<u8>> {
        let n = data.len().checked_sub(12).ok_or(CONNECT)?;
        let nonce = Nonce::try_assume_unique_for_key(&data[n..]).map_err(|_| CONNECT)?;
        Ok(self
            .key
            .open_in_place(nonce, Aad::from(user.as_bytes()), &mut data[..n])
            .map_err(|_| CONNECT)?
            .to_vec())
    }
    fn tokens(&self, user: Uuid, data: Vec<u8>) -> Result<Tokens> {
        serde_json::from_slice(&self.open(user, data)?).map_err(|_| CONNECT)
    }
    fn encrypt(&self, user: Uuid, t: &Tokens) -> Result<Vec<u8>> {
        self.seal(user, serde_json::to_vec(t).map_err(|_| ApiError::Internal)?)
    }
    pub(crate) async fn authorize(
        &self,
        pool: &PgPool,
        user: Uuid,
    ) -> Result<SimklAuthorizeResponse> {
        let state = URL_SAFE_NO_PAD.encode(random::<32>()?);
        let verifier = URL_SAFE_NO_PAD.encode(random::<32>()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        db::authorize(
            pool,
            user,
            &Sha256::digest(&state),
            self.seal(user, verifier.into_bytes())?,
        )
        .await?;
        let mut url = self.authorize.clone();
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.client.as_str()),
            ("redirect_uri", &self.redirect),
            ("response_type", "code"),
            ("scope", "media:read media:write"),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        Ok(SimklAuthorizeResponse {
            authorize_url: url.into(),
        })
    }
    async fn oauth(&self, path: &str, fields: &[(&str, &str)]) -> Result<reqwest::Response> {
        let req = self.http.post(format!("{}/oauth2/{path}", self.base));
        let req = if self.secret.is_empty() {
            let mut form = fields.to_vec();
            form.push(("client_id", &self.client));
            req.form(&form)
        } else {
            req.basic_auth(&self.client, Some(&self.secret))
                .form(fields)
        };
        req.send().await.map_err(|_| upstream())
    }
    async fn exchange(&self, fields: &[(&str, &str)]) -> Result<Tokens> {
        let response = self.oauth("token", fields).await?;
        if matches!(response.status().as_u16(), 400 | 401 | 403) {
            let body = response.json::<Value>().await.unwrap_or_default();
            // Solo el código: el resto de la respuesta podría repetir lo enviado.
            let code: String = body["error"]
                .as_str()
                .unwrap_or("sin código")
                .chars()
                .filter(|c| c.is_ascii_lowercase() || *c == '_')
                .take(40)
                .collect();
            eprintln!("Simkl rechazó una petición de token: {code}");
            // Un secreto mal configurado no invalida el permiso de nadie.
            if matches!(code.as_str(), "rate_limit" | "invalid_client") {
                return Err(upstream());
            }
            return Err(INVALID);
        }
        let t: Tokens = response
            .error_for_status()
            .map_err(|_| upstream())?
            .json()
            .await
            .map_err(|_| upstream())?;
        if t.access_token.is_empty() || t.refresh_token.is_empty() || t.expires_in <= 0 {
            return Err(upstream());
        }
        Ok(t)
    }
    pub(crate) async fn revoke(&self, user: Uuid, old: Option<Vec<u8>>) {
        if let Some(t) = old.and_then(|data| self.tokens(user, data).ok()) {
            let _ = self.oauth("revoke", &[("token", &t.refresh_token)]).await;
        }
    }
    pub(crate) async fn callback(
        &self,
        pool: &PgPool,
        user: Uuid,
        input: SimklCallback,
    ) -> Result<SimklStatus> {
        if input.iss != "https://simkl.com" || input.code.is_empty() {
            return Err(INVALID);
        }
        let encrypted = db::consume(pool, user, &Sha256::digest(input.state))
            .await?
            .ok_or(INVALID)?;
        let verifier = String::from_utf8(self.open(user, encrypted)?).map_err(|_| INVALID)?;
        let t = self
            .exchange(&[
                ("grant_type", "authorization_code"),
                ("code", &input.code),
                ("redirect_uri", &self.redirect),
                ("code_verifier", &verifier),
            ])
            .await?;
        let old = db::replace(
            pool,
            user,
            Some((
                self.encrypt(user, &t)?,
                t.expires_in,
                t.writable().unwrap_or(false),
            )),
        )
        .await?;
        self.revoke(user, old).await;
        status(pool, user, true).await
    }
    pub(crate) async fn disconnect(&self, pool: &PgPool, user: Uuid) -> Result<()> {
        self.revoke(user, db::replace(pool, user, None).await?)
            .await;
        Ok(())
    }
    pub(crate) async fn configure(
        &self,
        pool: &PgPool,
        user: Uuid,
        input: SimklSettings,
    ) -> Result<SimklStatus> {
        db::configure(pool, user, input.send_changes).await?;
        status(pool, user, true).await
    }
    async fn access(
        &self,
        pool: &PgPool,
        user: Uuid,
        grant: Uuid,
        rejected: Option<&str>,
        write: bool,
    ) -> Result<String> {
        let mut tx = pool.begin().await?;
        let (data, early) = db::locked_tokens(&mut tx, user, grant, write)
            .await?
            .ok_or(CONNECT)?;
        let t = self.tokens(user, data)?;
        if !rejected.map_or(early, |old| old == t.access_token) {
            return Ok(t.access_token);
        }
        match self
            .exchange(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", &t.refresh_token),
            ])
            .await
        {
            Ok(next) => {
                db::refresh(
                    &mut tx,
                    user,
                    self.encrypt(user, &next)?,
                    next.expires_in,
                    next.writable(),
                )
                .await?;
                tx.commit().await?;
                if write && next.writable() == Some(false) {
                    return Err(CONNECT);
                }
                Ok(next.access_token)
            }
            Err(ApiError::BadRequest(_)) => {
                db::reject(&mut tx, user).await?;
                tx.commit().await?;
                Err(CONNECT)
            }
            Err(e) => Err(e),
        }
    }
    async fn sync(
        &self,
        pool: &PgPool,
        user: Uuid,
        grant: Uuid,
        path: &str,
        date: Option<&str>,
        body: Option<&Value>,
    ) -> Result<Value> {
        let url = format!("{}/sync/{path}", self.base);
        let mut rejected = None;
        for _ in 0..2 {
            let token = self
                .access(pool, user, grant, rejected.as_deref(), body.is_some())
                .await?;
            let req = if let Some(body) = body {
                self.http.post(&url).json(body)
            } else {
                self.http.get(&url)
            };
            let req = if let Some(date) = date {
                req.query(&[("date_from", date)])
            } else {
                req
            };
            let response = req
                .bearer_auth(&token)
                .query(&[
                    ("client_id", self.client.as_str()),
                    ("app-name", "GlyphLog"),
                    ("app-version", "1.0"),
                ])
                .send()
                .await
                .map_err(|_| upstream())?;
            let code = response.status();
            if code == StatusCode::UNAUTHORIZED {
                rejected = Some(token);
                continue;
            }
            let value = response.json::<Value>().await;
            if code.is_success() {
                return value.map_err(|_| upstream());
            }
            let v = value.unwrap_or_default();
            if code == StatusCode::FORBIDDEN && v["error"] == "insufficient_scope" {
                db::readonly(pool, user, grant).await?;
                return Err(CONNECT);
            }
            if body.is_some() && matches!(code.as_u16(), 400 | 422) && v["error"] != "rate_limit" {
                return Err(ApiError::BadRequest("Simkl rechazó el elemento."));
            }
            return Err(upstream());
        }
        Err(upstream())
    }
}
pub(crate) async fn status(pool: &PgPool, user: Uuid, available: bool) -> Result<SimklStatus> {
    if available && let Some(s) = db::status(pool, user).await? {
        return Ok(s);
    }
    Ok(SimklStatus {
        available,
        ..Default::default()
    })
}
