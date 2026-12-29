//! Alta y acceso web sobre las mismas cuentas y hashes que FastAPI.

use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    account_input::{Credentials, normalize_email},
    auth_repository::{self, Account},
    error::ApiError,
    google_auth::{GoogleVerifier, INVALID_GOOGLE_TOKEN},
    rate_limit::RateLimiter,
};

const DUPLICATE_EMAIL: &str = "Ya existe una cuenta con este email";
const WRONG_CREDENTIALS: ApiError = ApiError::Unauthorized("Email o contraseña incorrectos");
const DUMMY_HASH: &str = "$2b$12$SzVRk9lPDV/CyWEnZKKnGegpfWmxCj4bZh2YBjYwBwU156B9t7.I2";

pub(crate) struct AccountService {
    key: EncodingKey,
    algorithm: Algorithm,
    expiry_minutes: i64,
    google: GoogleVerifier,
    pub(crate) limiter: RateLimiter,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct TokenResponse {
    access_token: String,
    #[schema(pattern = "^bearer$")]
    token_type: &'static str,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct RegisterResponse {
    user: UserResponse,
    #[serde(flatten)]
    token: TokenResponse,
}

#[derive(utoipa::ToSchema, Serialize)]
struct UserResponse {
    id: Uuid,
    email: String,
}

impl RegisterResponse {
    pub(crate) fn user_id(&self) -> Uuid {
        self.user.id
    }
}

#[derive(Serialize)]
struct Claims {
    sub: Uuid,
    exp: i64,
    iat: i64,
}

impl AccountService {
    pub(crate) fn new(
        signing_key: &str,
        algorithm: Algorithm,
        config: crate::AccountConfig,
    ) -> Self {
        Self {
            key: EncodingKey::from_secret(signing_key.as_bytes()),
            algorithm,
            expiry_minutes: config.access_token_expire_minutes,
            google: GoogleVerifier::new(config.google_client_id, config.google_jwks_url),
            limiter: RateLimiter::new(&config.rate_limit_register, &config.rate_limit_login),
        }
    }

    pub(crate) async fn register(
        &self,
        pool: &PgPool,
        credentials: Credentials,
    ) -> Result<RegisterResponse, ApiError> {
        if auth_repository::account_by_email(pool, &credentials.email)
            .await?
            .is_some()
        {
            return Err(ApiError::Conflict(DUPLICATE_EMAIL));
        }
        // bcrypt ocupa CPU. spawn_blocking permite seguir atendiendo I/O durante el hash.
        let hash = tokio::task::spawn_blocking(move || {
            bcrypt::hash(bcrypt_bytes(&credentials.password), bcrypt::DEFAULT_COST)
        })
        .await
        .map_err(|_| ApiError::Internal)?
        .map_err(|_| ApiError::Internal)?;
        let user =
            auth_repository::insert_account(pool, &credentials.email, Some(&hash), "local", None)
                .await
                .map_err(|error| map_integrity(error, false))?;
        self.register_response(user)
    }

    /// Devuelve el token de acceso y el id de la persona, que la ruta necesita
    /// para abrir la sesión con cookie de refresco.
    pub(crate) async fn login(
        &self,
        pool: &PgPool,
        credentials: Credentials,
    ) -> Result<(TokenResponse, Uuid), ApiError> {
        let user = auth_repository::account_by_email(pool, &credentials.email).await?;
        let hash = user.as_ref().and_then(|user| user.hashed_password.clone());
        let has_password = hash.is_some();
        // Mismo trabajo de bcrypt para una cuenta inexistente o sin contraseña.
        let verified = tokio::task::spawn_blocking(move || {
            bcrypt::verify(
                bcrypt_bytes(&credentials.password),
                hash.as_deref().unwrap_or(DUMMY_HASH),
            )
        })
        .await
        .map_err(|_| ApiError::Internal)?
        .map_err(|_| ApiError::Internal)?;
        let user = user
            .filter(|_| has_password && verified)
            .ok_or(WRONG_CREDENTIALS)?;
        Ok((self.issue_token(user.id)?, user.id))
    }

    pub(crate) async fn google(
        &self,
        pool: &PgPool,
        token: &str,
    ) -> Result<RegisterResponse, ApiError> {
        let identity = self.google.verify(token).await?;
        let email = normalize_email(&identity.email).ok_or(INVALID_GOOGLE_TOKEN)?;
        // El email se lee antes que la identidad: si otra petición crea esta misma cuenta
        // entre las dos lecturas, la segunda la encuentra.
        let same_email = auth_repository::account_by_email(pool, &email).await?;
        if let Some(user) = auth_repository::google_account(pool, &identity.sub).await? {
            return self.register_response(user);
        }
        if let Some(user) = same_email {
            return Err(google_email_conflict(&user));
        }
        match auth_repository::insert_account(pool, &email, None, "google", Some(&identity.sub))
            .await
        {
            Ok(user) => self.register_response(user),
            Err(error) if duplicate_email(&error) => {
                // El INSERT falló en su propia transacción. La consulta puede leer al ganador,
                // que puede ser otra petición de la misma persona (un doble clic).
                if let Some(user) = auth_repository::google_account(pool, &identity.sub).await? {
                    return self.register_response(user);
                }
                let user = auth_repository::account_by_email(pool, &email)
                    .await?
                    .ok_or(ApiError::Conflict(
                        "Error al crear la cuenta con Google. Inténtalo de nuevo.",
                    ))?;
                Err(google_email_conflict(&user))
            }
            Err(error) => Err(map_integrity(error, true)),
        }
    }

    fn register_response(&self, user: Account) -> Result<RegisterResponse, ApiError> {
        let token = self.issue_token(user.id)?;
        let user = UserResponse {
            id: user.id,
            email: user.email,
        };
        Ok(RegisterResponse { user, token })
    }

    pub(crate) fn issue_token(&self, id: Uuid) -> Result<TokenResponse, ApiError> {
        let iat = Utc::now().timestamp();
        let exp = self
            .expiry_minutes
            .checked_mul(60)
            .and_then(|seconds| iat.checked_add(seconds))
            .ok_or(ApiError::Internal)?;
        let claims = Claims { sub: id, exp, iat };
        let access_token = encode(&Header::new(self.algorithm), &claims, &self.key)
            .map_err(|_| ApiError::Internal)?;
        Ok(TokenResponse {
            access_token,
            token_type: "bearer",
        })
    }
}

fn bcrypt_bytes(password: &str) -> &[u8] {
    // Python corta el UTF-8 ya codificado. El byte 72 puede estar dentro de un carácter.
    let bytes = password.as_bytes();
    &bytes[..bytes.len().min(72)]
}

fn duplicate_email(error: &sqlx::Error) -> bool {
    error.as_database_error().is_some_and(|error| {
        error.is_unique_violation()
            && matches!(
                error.constraint(),
                Some("ix_users_email" | "users_email_key")
            )
    })
}

fn map_integrity(error: sqlx::Error, google: bool) -> ApiError {
    if duplicate_email(&error) {
        ApiError::Conflict(DUPLICATE_EMAIL)
    } else if error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code.starts_with("23"))
    {
        ApiError::Conflict(if google {
            "Error de integridad al crear la cuenta"
        } else {
            "Error de integridad en los datos"
        })
    } else {
        error.into()
    }
}

fn google_email_conflict(user: &Account) -> ApiError {
    if user.provider == "local" {
        ApiError::Conflict(
            "Ya existe una cuenta con este email. Inicia sesión con tu contraseña y vincula Google desde tu perfil.",
        )
    } else {
        ApiError::Conflict("Email ya vinculado a otra cuenta de Google")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_python_bcrypt_hash_with_truncated_utf8() {
        // Generado por bcrypt.hashpw(bytes[:72], bcrypt.gensalt(rounds=4)) en Python.
        let hash = "$2b$04$fl8xxHrmfJJnSeKsFKRU1u8dMXpFJDeF2xbJbutCsnKd.unWTKoEy";
        assert!(bcrypt::verify(bcrypt_bytes(&format!("{}éx", "a".repeat(71))), hash).unwrap());
        assert!(!bcrypt::verify(bcrypt_bytes(&format!("{}ëx", "b".repeat(71))), hash).unwrap());
    }
}
