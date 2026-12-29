//! Transacciones de emparejamiento, activación y revocación de Companion.

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    account_input::{Activation, AssistantTokenRequest},
    auth::{self, JwtVerifier},
    device_repository,
    error::ApiError,
};

const PAIRING_TTL: TimeDelta = TimeDelta::minutes(5);
const DEVICE_TTL: TimeDelta = TimeDelta::days(90);
const MAX_ACTIVE_DEVICES: i64 = 5;
const DEVICE_LIMIT: &str = "Has alcanzado el límite de 5 dispositivos activos. Revoca un dispositivo existente antes de emparejar uno nuevo.";

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = PairingCodeResponse)]
pub(crate) struct PairingResponse {
    pairing_code: String,
    expires_in: i64,
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = ActivateDeviceResponse)]
pub(crate) struct ActivationResponse {
    device_token: String,
    device_id: Uuid,
    device_name: String,
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = DeviceListResponse)]
pub(crate) struct DeviceList {
    devices: Vec<DeviceResponse>,
}

#[derive(utoipa::ToSchema, Serialize)]
struct DeviceResponse {
    id: Uuid,
    device_name: String,
    #[schema(required, format = DateTime)]
    last_used_at: Option<String>,
    is_revoked: bool,
    #[schema(format = DateTime)]
    expires_at: String,
    #[schema(format = DateTime)]
    created_at: String,
    #[schema(value_type = crate::openapi::DeviceScope)]
    scope: String,
}

pub(crate) async fn pair(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<PairingResponse, ApiError> {
    // El repositorio toma prestada la conexión. El servicio decide cuándo confirmar.
    // https://aprenderust.dev/referencias-y-prestamos
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    if device_repository::active_count(&mut tx, user).await? >= MAX_ACTIVE_DEVICES {
        return Err(ApiError::Conflict(DEVICE_LIMIT));
    }
    // La limpieza heredada es global y se confirma junto con el nuevo código.
    device_repository::cleanup_expired_codes(&mut tx, Utc::now()).await?;
    let now = Utc::now();
    let code = hex::encode_upper(random_bytes::<3>()?);
    let (_, hash) = device_credential()?;
    device_repository::insert_pending(
        &mut tx,
        user,
        &code,
        &hash,
        now + PAIRING_TTL,
        now + DEVICE_TTL,
    )
    .await?;
    tx.commit().await?;
    Ok(PairingResponse {
        pairing_code: code,
        expires_in: PAIRING_TTL.num_seconds(),
    })
}

/// Crea un token de asistente (MCP) para la sesión web, sin emparejamiento:
/// el usuario ya está autenticado y el token se devuelve una única vez.
pub(crate) async fn create_assistant(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<AssistantTokenRequest, ApiError>,
) -> Result<ActivationResponse, ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let request = request?;
    if device_repository::active_count(&mut tx, user).await? >= MAX_ACTIVE_DEVICES {
        return Err(ApiError::Conflict(DEVICE_LIMIT));
    }
    let (token, hash) = device_credential()?;
    let device_id = device_repository::insert_active(
        &mut tx,
        user,
        &request.name,
        &hash,
        auth::ASSISTANT_SCOPE,
        Utc::now() + DEVICE_TTL,
    )
    .await?;
    tx.commit().await?;
    Ok(ActivationResponse {
        device_token: token,
        device_id,
        device_name: request.name,
    })
}

pub(crate) async fn activate(
    pool: &PgPool,
    activation: Activation,
) -> Result<ActivationResponse, ApiError> {
    let mut tx = pool.begin().await?;
    let device = device_repository::by_code(&mut tx, &activation.code)
        .await?
        .ok_or(ApiError::Missing(
            "Código de emparejamiento no encontrado o ya utilizado.",
        ))?;
    let now = Utc::now();
    if device.pairing_expires_at.is_some_and(|expiry| expiry < now) {
        device_repository::revoke(&mut tx, device.id, device.user_id).await?;
        // FastAPI revierte la revocación del código al devolver 410.
        tx.rollback().await?;
        return Err(ApiError::Gone(
            "El código de emparejamiento ha expirado. Genera uno nuevo desde GlyphLog.",
        ));
    }
    let (token, hash) = device_credential()?;
    device_repository::activate(
        &mut tx,
        device.id,
        &activation.name,
        &hash,
        now + DEVICE_TTL,
    )
    .await?;
    tx.commit().await?;
    Ok(ActivationResponse {
        device_token: token,
        device_id: device.id,
        device_name: activation.name,
    })
}

pub(crate) async fn list(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<DeviceList, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let devices = device_repository::list(&mut db, user)
        .await?
        .into_iter()
        .map(|row| DeviceResponse {
            id: row.id,
            device_name: row.device_name,
            last_used_at: row.last_used_at.map(timestamp),
            is_revoked: row.is_revoked,
            expires_at: timestamp(row.expires_at),
            created_at: timestamp(row.created_at),
            scope: row.scope,
        })
        .collect();
    Ok(DeviceList { devices })
}

pub(crate) async fn revoke(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    device_id: Result<Uuid, ApiError>,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    // La autenticación es una dependencia y FastAPI la resuelve antes de validar el UUID.
    if !device_repository::revoke(&mut tx, device_id?, user).await? {
        return Err(ApiError::Missing(
            "Dispositivo no encontrado o ya revocado.",
        ));
    }
    tx.commit().await?;
    Ok(())
}

fn random_bytes<const N: usize>() -> Result<[u8; N], ApiError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| ApiError::Internal)?;
    Ok(bytes)
}

fn device_credential() -> Result<(String, String), ApiError> {
    let token = format!("dt_{}", hex::encode(random_bytes::<32>()?));
    let hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    Ok((token, hash))
}

fn timestamp(value: DateTime<Utc>) -> String {
    // Pydantic usa seis decimales si PostgreSQL devuelve microsegundos distintos de cero.
    let precision = if value.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    value.to_rfc3339_opts(precision, true)
}
