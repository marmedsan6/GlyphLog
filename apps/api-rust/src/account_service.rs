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
    feedback_service::Admin,
    google_auth::{GoogleVerifier, INVALID_GOOGLE_TOKEN},
    rate_limit::{AccountLimiter, RateLimiter},
    recovery_service,
};

const DUPLICATE_EMAIL: &str = "Ya existe una cuenta con este email";
const WRONG_CREDENTIALS: ApiError = ApiError::Unauthorized("Email o contraseña incorrectos");
const DUMMY_HASH: &str = "$2b$12$SzVRk9lPDV/CyWEnZKKnGegpfWmxCj4bZh2YBjYwBwU156B9t7.I2";

pub(crate) struct AccountService {
    key: EncodingKey,
    algorithm: Algorithm,
    expiry_minutes: i64,
    google: GoogleVerifier,
    pub(crate) turnstile: crate::turnstile::Turnstile,
    failures: crate::rate_limit::CaptchaFailures,
    pub(crate) mailer: Option<std::sync::Arc<crate::Mailer>>,
    pub(crate) limiter: RateLimiter,
    login_attempts: AccountLimiter,
    /// Quién puede abrir el buzón de mensajes.
    pub(crate) admin: Admin,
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
    /// Código de recuperación. Solo al registrarse con contraseña, y solo esta vez.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    recovery_code: Option<String>,
}

#[derive(utoipa::ToSchema, Serialize)]
struct UserResponse {
    id: Uuid,
    email: String,
}

#[derive(Serialize)]
struct Claims {
    sub: Uuid,
    /// Sesión de la que sale: al cerrarla, el token deja de valer.
    sid: Uuid,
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
            mailer: config.mailer,
            failures: Default::default(),
            turnstile: crate::turnstile::Turnstile::new(
                config.turnstile_secret,
                config.turnstile_hostname,
                config.turnstile_url,
            ),
            limiter: RateLimiter::new(&config.rate_limit_register, &config.rate_limit_login),
            login_attempts: AccountLimiter::new(&config.rate_limit_login_account),
            admin: Admin(config.admin_user_id),
        }
    }

    pub(crate) async fn register(
        &self,
        pool: &PgPool,
        credentials: Credentials,
    ) -> Result<(Account, String), ApiError> {
        self.turnstile
            .check(credentials.captcha_token.as_deref(), "register")
            .await?;
        if auth_repository::account_by_email(pool, &credentials.email)
            .await?
            .is_some()
        {
            return Err(ApiError::Conflict(DUPLICATE_EMAIL));
        }
        let hash = hash_password(credentials.password).await?;
        let (code, code_hash) = recovery_service::new_code()?;
        let user = auth_repository::insert_account(
            pool,
            &credentials.email,
            Some(&hash),
            "local",
            None,
            Some(&code_hash),
        )
        .await
        .map_err(|error| map_integrity(error, false))?;
        Ok((user, code))
    }

    /// Devuelve la cuenta con el hash que se ha comprobado: la sesión solo se abre si
    /// la contraseña sigue siendo esa.
    pub(crate) async fn login(
        &self,
        pool: &PgPool,
        credentials: Credentials,
    ) -> Result<Account, ApiError> {
        // Antes de mirar la base: el freno es el mismo exista o no el correo.
        if self.turnstile.enabled() && self.failures.required(&credentials.email, false)? {
            self.turnstile
                .check(credentials.captcha_token.as_deref(), "login")
                .await
                .map_err(|e| match e {
                    ApiError::BadRequest(_) => ApiError::CaptchaRequired,
                    other => other,
                })?;
        }
        self.login_attempts.attempt(&credentials.email)?;
        let user = auth_repository::account_by_email(pool, &credentials.email).await?;
        let hash = user.as_ref().and_then(|user| user.hashed_password.clone());
        let has_password = hash.is_some();
        // Mismo trabajo de bcrypt para una cuenta inexistente o sin contraseña.
        let hash = hash.unwrap_or_else(|| DUMMY_HASH.to_owned());
        let verified = verify_password(credentials.password, hash).await?;
        let Some(user) = user.filter(|_| has_password && verified) else {
            if self.turnstile.enabled() && self.failures.required(&credentials.email, true)? {
                return Err(ApiError::CaptchaRequired);
            }
            return Err(WRONG_CREDENTIALS);
        };
        self.failures.reset(&credentials.email)?;
        self.login_attempts.succeeded(&credentials.email)?;
        Ok(user)
    }

    /// Quien acaba de recuperar la cuenta no arrastra los fallos con la contraseña anterior.
    pub(crate) fn forgive(&self, email: &str) -> Result<(), ApiError> {
        self.failures.reset(email)?;
        self.login_attempts.succeeded(email)
    }

    pub(crate) async fn google(&self, pool: &PgPool, token: &str) -> Result<Account, ApiError> {
        let identity = self.google.verify(token).await?;
        let email = normalize_email(&identity.email).ok_or(INVALID_GOOGLE_TOKEN)?;
        // El email se lee antes que la identidad: si otra petición crea esta misma cuenta
        // entre las dos lecturas, la segunda la encuentra.
        let same_email = auth_repository::account_by_email(pool, &email).await?;
        if let Some(user) = auth_repository::google_account(pool, &identity.sub).await? {
            return Ok(user);
        }
        if let Some(user) = same_email {
            return Err(google_email_conflict(&user));
        }
        let sub = Some(identity.sub.as_str());
        match auth_repository::insert_account(pool, &email, None, "google", sub, None).await {
            Ok(user) => Ok(user),
            Err(error) if duplicate_email(&error) => {
                // El INSERT falló en su propia transacción. La consulta puede leer al ganador,
                // que puede ser otra petición de la misma persona (un doble clic).
                if let Some(user) = auth_repository::google_account(pool, &identity.sub).await? {
                    return Ok(user);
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

    pub(crate) async fn link_google(
        &self,
        pool: &PgPool,
        jwt: &crate::auth::JwtVerifier,
        bearer: &str,
        token: Result<String, ApiError>,
    ) -> Result<(), ApiError> {
        let session =
            crate::auth::authenticate_session(&mut *pool.acquire().await?, jwt, bearer).await?;
        if session.session_id.is_none() {
            return Err(ApiError::Unauthorized(
                "Inicia sesión de nuevo para vincular Google",
            ));
        }
        let identity = self
            .google
            .verify(&token?)
            .await
            .map_err(|error| match error {
                ApiError::Unauthorized(_) => {
                    ApiError::BadRequest("El acceso de Google no es válido o ha caducado")
                }
                other => other,
            })?;
        let email = normalize_email(&identity.email)
            .ok_or(ApiError::BadRequest("Correo de Google no válido"))?;
        let mut tx = pool.begin().await?;
        auth_repository::lock_user(&mut tx, session.user_id).await?;
        crate::auth::authenticate_session(&mut tx, jwt, bearer).await?;
        match auth_repository::link_google(&mut tx, session.user_id, &email, &identity.sub).await {
            Ok(true) => {
                crate::mail_repository::invalidate(&mut tx, session.user_id, "confirm").await?;
                tx.commit().await?;
            }
            Ok(false) => {
                return Err(ApiError::Conflict(
                    "El correo de Google debe coincidir con el de tu cuenta y no puedes sustituir una vinculación existente.",
                ));
            }
            Err(e)
                if e.as_database_error()
                    .is_some_and(|e| e.is_unique_violation()) =>
            {
                return Err(ApiError::Conflict(
                    "Esa cuenta de Google ya está vinculada a otra cuenta de GlyphLog.",
                ));
            }
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }

    pub(crate) fn register_response(
        &self,
        user: Account,
        session: Uuid,
        recovery_code: Option<String>,
    ) -> Result<RegisterResponse, ApiError> {
        let token = self.issue_token(user.id, session)?;
        let user = UserResponse {
            id: user.id,
            email: user.email,
        };
        Ok(RegisterResponse {
            user,
            token,
            recovery_code,
        })
    }

    pub(crate) fn issue_token(&self, id: Uuid, session: Uuid) -> Result<TokenResponse, ApiError> {
        let iat = Utc::now().timestamp();
        let exp = self
            .expiry_minutes
            .checked_mul(60)
            .and_then(|seconds| iat.checked_add(seconds))
            .ok_or(ApiError::Internal)?;
        let claims = Claims {
            sub: id,
            sid: session,
            exp,
            iat,
        };
        let access_token = encode(&Header::new(self.algorithm), &claims, &self.key)
            .map_err(|_| ApiError::Internal)?;
        Ok(TokenResponse {
            access_token,
            token_type: "bearer",
        })
    }
}

// bcrypt ocupa CPU. spawn_blocking permite seguir atendiendo I/O durante el hash.
pub(crate) async fn hash_password(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || bcrypt::hash(bcrypt_bytes(&password), bcrypt::DEFAULT_COST))
        .await
        .map_err(|_| ApiError::Internal)?
        .map_err(|_| ApiError::Internal)
}

pub(crate) async fn verify_password(password: String, hash: String) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || bcrypt::verify(bcrypt_bytes(&password), &hash))
        .await
        .map_err(|_| ApiError::Internal)?
        .map_err(|_| ApiError::Internal)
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
    if !user.google_linked {
        ApiError::Conflict(
            "Ya existe una cuenta con este email. Inicia sesión con tu contraseña y vincula Google desde tu perfil.",
        )
    } else {
        ApiError::Conflict("Email ya vinculado a otra cuenta de Google")
    }
}

pub(crate) async fn unlink_google(
    pool: &PgPool,
    jwt: &crate::auth::JwtVerifier,
    bearer: &str,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let session = crate::auth::authenticate_session(&mut tx, jwt, bearer).await?;
    if session.session_id.is_none() {
        return Err(ApiError::Unauthorized("Inicia sesión de nuevo"));
    }
    auth_repository::lock_user(&mut tx, session.user_id).await?;
    crate::auth::authenticate_session(&mut tx, jwt, bearer).await?;
    if !auth_repository::unlink_google(&mut tx, session.user_id).await? {
        return Err(ApiError::Conflict(
            "No puedes desvincular Google porque tu cuenta no tiene contraseña.",
        ));
    }
    tx.commit().await?;
    Ok(())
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
