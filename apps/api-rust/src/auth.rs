//! Validación de JWT y credenciales de dispositivo emitidas por GlyphLog.

use axum::http::{HeaderMap, header::AUTHORIZATION};
use chrono::{TimeDelta, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, errors::ErrorKind};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{auth_repository, error::ApiError};

#[derive(Clone)]
pub(crate) struct JwtVerifier {
    key: DecodingKey,
    rules: Validation,
}

impl JwtVerifier {
    pub(crate) fn new(signing_key: &str, algorithm: Algorithm) -> Self {
        let mut rules = Validation::new(algorithm);
        rules.required_spec_claims.clear();
        rules.leeway = 0;
        rules.validate_nbf = true;
        Self {
            key: DecodingKey::from_secret(signing_key.as_bytes()),
            rules,
        }
    }

    fn verify(&self, token: &str) -> Result<WebSession, ApiError> {
        let invalid = || ApiError::Unauthorized("Token inválido");
        let decoded =
            decode::<Value>(token, &self.key, &self.rules).map_err(|error| match error.kind() {
                ErrorKind::ExpiredSignature => ApiError::Unauthorized("Token expirado"),
                _ => invalid(),
            })?;
        let claims = decoded.claims;
        let now = Utc::now().timestamp();
        if let Some(issued_at) = claims.get("iat")
            && claim_time(issued_at).is_none_or(|value| value > now)
        {
            return Err(invalid());
        }
        if let Some(expires_at) = claims.get("exp") {
            let value = claim_time(expires_at).ok_or_else(invalid)?;
            if value <= now {
                return Err(ApiError::Unauthorized("Token expirado"));
            }
        }
        if claims.get("jti").is_some_and(|id| !id.is_string()) {
            return Err(invalid());
        }
        let subject = match claims.get("sub") {
            None => "",
            Some(subject) => subject.as_str().ok_or_else(invalid)?,
        };
        if subject.is_empty() {
            return Err(ApiError::Unauthorized("Token inválido: falta el subject"));
        }
        let user_id = Uuid::parse_str(subject)
            .map_err(|_| ApiError::Unauthorized("Token inválido: subject no es un UUID válido"))?;
        let session_id = claims
            .get("sid")
            .map(|id| {
                id.as_str()
                    .and_then(|id| Uuid::parse_str(id).ok())
                    .ok_or_else(invalid)
            })
            .transpose()?;
        Ok(WebSession {
            user_id,
            session_id,
        })
    }
}

fn claim_time(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

/// De quién es el token y de qué sesión salió (`sid`, la familia de `auth_sessions`).
/// Los emitidos antes de que existiera `sid` no la llevan y caducan solos en una hora.
#[derive(Debug)]
pub(crate) struct WebSession {
    pub(crate) user_id: Uuid,
    pub(crate) session_id: Option<Uuid>,
}

pub(crate) struct AuthenticatedUser {
    pub(crate) id: Uuid,
    pub(crate) source: &'static str,
}

pub(crate) fn bearer_token(headers: &HeaderMap) -> Result<&str, ApiError> {
    let authorization = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let (scheme, token) = authorization.split_once(' ').unwrap_or((authorization, ""));
    if scheme.eq_ignore_ascii_case("bearer") {
        Ok(token)
    } else {
        Err(ApiError::Unauthorized("Not authenticated"))
    }
}

pub(crate) async fn authenticate(
    db: &mut PgConnection,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<AuthenticatedUser, ApiError> {
    if token.starts_with("dt_") {
        return authenticate_device(db, token).await;
    }
    let id = authenticate_jwt(db, jwt, token).await?;
    Ok(AuthenticatedUser { id, source: "web" })
}

pub(crate) async fn authenticate_jwt(
    db: &mut PgConnection,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<Uuid, ApiError> {
    Ok(authenticate_session(db, jwt, token).await?.user_id)
}

/// Para emitir credenciales que sobreviven a la sesión. Retiene la cuenta (`FOR KEY SHARE`) y
/// solo entonces mira la sesión: un cierre o una recuperación que se confirme mientras se
/// espera también vale para esta petición.
pub(crate) async fn authenticate_jwt_holding(
    db: &mut PgConnection,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<Uuid, ApiError> {
    let user = jwt.verify(token)?.user_id;
    if !crate::session_repository::hold_user(db, user).await? {
        return Err(ApiError::Unauthorized("Usuario no encontrado"));
    }
    authenticate_jwt(db, jwt, token).await
}

/// Un JWT vale hasta que caduca, así que por sí solo seguiría sirviendo una hora
/// después de cerrar la sesión. Por eso se mira también que la sesión siga abierta.
pub(crate) async fn authenticate_session(
    db: &mut PgConnection,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<WebSession, ApiError> {
    let session = jwt.verify(token)?;
    assert_user_exists(db, session.user_id).await?;
    if auth_repository::session_open(db, session.user_id, session.session_id).await? {
        Ok(session)
    } else {
        Err(ApiError::Unauthorized("La sesión está cerrada"))
    }
}

async fn authenticate_device(
    db: &mut PgConnection,
    token: &str,
) -> Result<AuthenticatedUser, ApiError> {
    let device = verified_device(db, token).await?;
    // La escritura de la colección puede necesitar users después de renovar el dispositivo.
    if !crate::session_repository::hold_user(db, device.user_id).await? {
        return Err(ApiError::Unauthorized("Usuario no encontrado"));
    }
    let now = Utc::now();
    if !auth_repository::touch_device(db, device.id, now, now + TimeDelta::days(90)).await? {
        return Err(ApiError::Unauthorized("Device token inválido o revocado"));
    }
    Ok(AuthenticatedUser {
        id: device.user_id,
        source: device_source(&device.scope),
    })
}

/// La consulta previa al catálogo no debe renovar el dispositivo ni bloquearlo.
/// La escritura vuelve a autenticar dentro de su propia transacción.
pub(crate) async fn lookup_owner(
    db: &mut PgConnection,
    jwt: &JwtVerifier,
    token: &str,
    editing: bool,
) -> Result<Uuid, ApiError> {
    if !token.starts_with("dt_") {
        return authenticate_jwt(db, jwt, token).await;
    }
    let device = verified_device(db, token).await?;
    if editing {
        require_assistant(device_source(&device.scope))?;
    }
    Ok(device.user_id)
}

pub(crate) async fn verified_device(
    db: &mut PgConnection,
    token: &str,
) -> Result<auth_repository::Device, ApiError> {
    let hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    let device = auth_repository::active_device(db, &hash)
        .await?
        .ok_or(ApiError::Unauthorized("Device token inválido o revocado"))?;
    let now = Utc::now();
    if device.expires_at < now {
        return Err(ApiError::Unauthorized(
            "Device token expirado. Vuelve a emparejar el dispositivo desde GlyphLog.",
        ));
    }
    if device.pairing_code.is_some() {
        return Err(ApiError::Unauthorized(
            "Este dispositivo no ha sido activado.",
        ));
    }
    assert_user_exists(db, device.user_id).await?;
    Ok(device)
}

/// Origen registrado en el historial de progreso según el tipo de token.
fn device_source(scope: &str) -> &'static str {
    if scope == ASSISTANT_SCOPE {
        ASSISTANT_SOURCE
    } else {
        "browser_extension"
    }
}

/// Tokens que el usuario crea para su asistente (MCP). Además de lo que puede
/// hacer la extensión, gestionan la colección: perfil, editar y borrar entradas.
pub(crate) const ASSISTANT_SCOPE: &str = "assistant";
const ASSISTANT_SOURCE: &str = "assistant";

/// Acepta el JWT de la web o un token de asistente; rechaza los de la extensión.
pub(crate) async fn authenticate_assistant(
    db: &mut PgConnection,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<AuthenticatedUser, ApiError> {
    let user = authenticate(db, jwt, token).await?;
    require_assistant(user.source)?;
    Ok(user)
}

fn require_assistant(source: &str) -> Result<(), ApiError> {
    if source == "browser_extension" {
        return Err(ApiError::Unauthorized(
            "Este token de dispositivo no tiene permiso para esta operación.",
        ));
    }
    Ok(())
}

async fn assert_user_exists(db: &mut PgConnection, id: Uuid) -> Result<(), ApiError> {
    if auth_repository::user_exists(db, id).await? {
        Ok(())
    } else {
        Err(ApiError::Unauthorized("Usuario no encontrado"))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::json;

    use super::*;

    const KEY: &str = "glyphlog-testing-only-secret-no-production";

    #[test]
    fn only_assistant_scope_is_recorded_as_assistant() {
        assert_eq!(device_source("assistant"), "assistant");
        assert_eq!(device_source("companion"), "browser_extension");
        assert_eq!(device_source(""), "browser_extension");
    }

    #[test]
    fn accepts_the_configured_algorithm_and_rejects_expired_tokens() {
        let verifier = JwtVerifier::new(KEY, Algorithm::HS256);
        let header = Header::new(Algorithm::HS256);
        let key = EncodingKey::from_secret(KEY.as_bytes());
        let user = Uuid::nil();
        let claims = json!({"sub": user, "exp": Utc::now().timestamp() + 60});
        let valid = encode(&header, &claims, &key).unwrap();
        assert_eq!(verifier.verify(&valid).unwrap().user_id, user);
        let claims = json!({"sub": user, "exp": Utc::now().timestamp() - 60});
        let expired = encode(&header, &claims, &key).unwrap();
        assert!(matches!(
            verifier.verify(&expired),
            Err(ApiError::Unauthorized("Token expirado"))
        ));
        let header = Header::new(Algorithm::HS384);
        let unexpected = encode(&header, &claims, &key).unwrap();
        assert!(matches!(
            verifier.verify(&unexpected),
            Err(ApiError::Unauthorized("Token inválido"))
        ));
    }

    #[test]
    fn validates_issued_at_only_when_present() {
        let verifier = JwtVerifier::new(KEY, Algorithm::HS256);
        let header = Header::new(Algorithm::HS256);
        let key = EncodingKey::from_secret(KEY.as_bytes());
        let user = Uuid::nil();
        let now = Utc::now().timestamp();

        for claims in [json!({"sub": user}), json!({"sub": user, "iat": now - 60})] {
            let token = encode(&header, &claims, &key).unwrap();
            assert_eq!(verifier.verify(&token).unwrap().user_id, user);
        }

        for issued_at in [json!(now + 60), json!("invalid timestamp")] {
            let claims = json!({"sub": user, "iat": issued_at, "exp": now + 120});
            let token = encode(&header, &claims, &key).unwrap();
            assert!(matches!(
                verifier.verify(&token),
                Err(ApiError::Unauthorized("Token inválido"))
            ));
        }
    }

    #[test]
    fn rejects_invalid_jwt_ids_and_missing_subjects() {
        let verifier = JwtVerifier::new(KEY, Algorithm::HS256);
        let header = Header::new(Algorithm::HS256);
        let key = EncodingKey::from_secret(KEY.as_bytes());
        let exp = Utc::now().timestamp() + 60;

        let claims = json!({"sub": Uuid::nil(), "exp": exp, "jti": 5});
        let token = encode(&header, &claims, &key).unwrap();
        assert!(matches!(
            verifier.verify(&token),
            Err(ApiError::Unauthorized("Token inválido"))
        ));

        for claims in [json!({"exp": exp}), json!({"sub": "", "exp": exp})] {
            let token = encode(&header, &claims, &key).unwrap();
            assert!(matches!(
                verifier.verify(&token),
                Err(ApiError::Unauthorized("Token inválido: falta el subject"))
            ));
        }
    }

    #[test]
    fn reads_bearer_scheme_case_insensitively() {
        let mut headers = HeaderMap::new();
        assert!(bearer_token(&headers).is_err());
        headers.insert(AUTHORIZATION, HeaderValue::from_static("bEaReR example"));
        assert_eq!(bearer_token(&headers).unwrap(), "example");
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Basic example"));
        assert!(bearer_token(&headers).is_err());
    }
}
