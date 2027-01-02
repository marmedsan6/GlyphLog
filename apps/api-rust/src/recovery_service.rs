//! Código de recuperación y cambio de contraseña (SPEC-recuperacion-cuenta.md).
//!
//! No hay correo de por medio: quien olvida la contraseña demuestra que la cuenta
//! es suya con un código que guardó antes. El código sirve una vez; al usarlo se
//! entrega otro. Cambiar la contraseña, por cualquiera de las dos vías, cierra las
//! demás sesiones y revoca dispositivos y asistentes (RF-6): si alguien más tenía
//! acceso, lo pierde en ese momento.

use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    account_input::{PasswordChange, PasswordConfirmation, RecoverRequest},
    account_service::{hash_password, verify_password},
    auth::{self, JwtVerifier},
    auth_repository, device_repository,
    error::ApiError,
    session_repository,
};

/// La misma respuesta para un correo que no existe, una cuenta de Google y un código
/// usado, sustituido o inventado: así no se puede averiguar qué correos tienen cuenta.
const WRONG_CODE: ApiError = ApiError::BadRequest("El correo o el código no son correctos");
/// 400 y no 401: la sesión es válida, y la web trataría un 401 como sesión caducada.
const WRONG_PASSWORD: ApiError = ApiError::BadRequest("La contraseña actual no es correcta");
const NO_PASSWORD: ApiError =
    ApiError::Conflict("Tu cuenta entra con Google: no tiene contraseña ni código");

/// Base32 de Crockford: sin I, L, O ni U, que se confunden al copiar a mano.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LENGTH: usize = 28;
const GROUP: usize = 4;

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct RecoveryCodeResponse {
    /// Se devuelve solo esta vez: el servidor guarda su hash.
    pub(crate) recovery_code: String,
}

/// Código nuevo y el hash que se guarda. Son 28 símbolos de 5 bits: 140 bits de azar.
pub(crate) fn new_code() -> Result<(String, Vec<u8>), ApiError> {
    let mut bytes = [0_u8; CODE_LENGTH];
    getrandom::fill(&mut bytes).map_err(|_| ApiError::Internal)?;
    // 256 es múltiplo de 32: quedarse con 5 bits de cada byte no sesga el reparto.
    let symbols = bytes.map(|byte| ALPHABET[usize::from(byte % 32)]);
    let code = symbols
        .chunks(GROUP)
        .map(String::from_utf8_lossy)
        .collect::<Vec<_>>()
        .join("-");
    let hash = hash_code(&code).ok_or(ApiError::Internal)?;
    Ok((code, hash))
}

/// Admite minúsculas, espacios y guiones, y lee como dígito las letras que no se usan
/// (EC-2). `None` si no tiene la forma de un código.
fn hash_code(typed: &str) -> Option<Vec<u8>> {
    let mut code = String::with_capacity(CODE_LENGTH);
    for symbol in typed.chars() {
        let symbol = match symbol.to_ascii_uppercase() {
            '-' | '–' | '—' => continue,
            c if c.is_whitespace() => continue,
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if code.len() == CODE_LENGTH || !symbol.is_ascii() || !ALPHABET.contains(&(symbol as u8)) {
            return None;
        }
        code.push(symbol);
    }
    (code.len() == CODE_LENGTH).then(|| Sha256::digest(code).to_vec())
}

/// Cambia la contraseña con el código y devuelve uno nuevo. El usado deja de valer.
pub(crate) async fn recover(
    pool: &PgPool,
    request: RecoverRequest,
) -> Result<RecoveryCodeResponse, ApiError> {
    let used = hash_code(&request.code).ok_or(WRONG_CODE)?;
    let user = auth_repository::user_by_recovery_code(pool, &request.email, &used)
        .await?
        .ok_or(WRONG_CODE)?;
    // bcrypt es caro a propósito: solo se paga cuando el código ya es bueno.
    let password = hash_password(request.new_password).await?;
    let (code, hash) = new_code()?;

    let mut tx = pool.begin().await?;
    auth_repository::lock_user(&mut tx, user).await?;
    // Con la fila bloqueada se comprueba otra vez el código: de dos peticiones
    // simultáneas con el mismo, la segunda ya no lo encuentra (EC-3).
    if !auth_repository::redeem_recovery_code(&mut tx, user, &used, &password, &hash).await? {
        return Err(WRONG_CODE);
    }
    crate::mail_repository::invalidate(&mut tx, user, "recover").await?;
    session_repository::revoke_all(&mut tx, user, None).await?;
    device_repository::revoke_all(&mut tx, user).await?;
    tx.commit().await?;
    Ok(RecoveryCodeResponse {
        recovery_code: code,
    })
}

/// Cambia la contraseña con la sesión abierta. Solo sigue viva la sesión que lo pide.
/// También cambia el código: quien hubiera visto el anterior podría deshacer el cambio.
pub(crate) async fn change_password(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<PasswordChange, ApiError>,
) -> Result<RecoveryCodeResponse, ApiError> {
    let session = auth::authenticate_session(&mut *pool.acquire().await?, jwt, token).await?;
    let request = request?;
    let current = check_password(pool, session.user_id, request.current_password).await?;
    let password = hash_password(request.new_password).await?;
    let (code, hash) = new_code()?;

    let mut tx = pool.begin().await?;
    let user = session.user_id;
    auth_repository::lock_user(&mut tx, user).await?;
    if !auth_repository::replace_password(&mut tx, user, &current, &password, &hash).await? {
        return Err(WRONG_PASSWORD);
    }
    crate::mail_repository::invalidate(&mut tx, user, "recover").await?;
    session_repository::revoke_all(&mut tx, user, session.session_id).await?;
    device_repository::revoke_all(&mut tx, user).await?;
    tx.commit().await?;
    Ok(RecoveryCodeResponse {
        recovery_code: code,
    })
}

/// Genera otro código y anula el anterior. Pide la contraseña porque el código la
/// sustituye: sin eso, un móvil desbloqueado bastaría para quedarse la cuenta.
pub(crate) async fn renew_code(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<PasswordConfirmation, ApiError>,
) -> Result<RecoveryCodeResponse, ApiError> {
    let session = auth::authenticate_session(&mut *pool.acquire().await?, jwt, token).await?;
    let request = request?;
    let current = check_password(pool, session.user_id, request.current_password).await?;
    let (code, hash) = new_code()?;
    // Si la contraseña cambió mientras se comprobaba, este permiso ya no vale.
    if !auth_repository::set_recovery_code(pool, session.user_id, &current, &hash).await? {
        return Err(WRONG_PASSWORD);
    }
    Ok(RecoveryCodeResponse {
        recovery_code: code,
    })
}

/// Comprueba la contraseña actual y devuelve el hash con el que se comparó.
async fn check_password(pool: &PgPool, user: Uuid, typed: String) -> Result<String, ApiError> {
    let hash = auth_repository::password_hash(pool, user)
        .await?
        .ok_or(NO_PASSWORD)?;
    if verify_password(typed, hash.clone()).await? {
        Ok(hash)
    } else {
        Err(WRONG_PASSWORD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_codigo_se_acepta_como_lo_escribiria_una_persona() {
        let (code, hash) = new_code().unwrap();
        assert_eq!(code.len(), 34, "{code}");
        assert_eq!(code.split('-').count(), 7);
        let typed = [
            code.clone(),
            code.to_lowercase(),
            code.replace('-', ""),
            format!("  {} ", code.replace('-', " ")),
            code.replace('0', "O").replace('1', "l"),
        ];
        for typed in typed {
            assert_eq!(hash_code(&typed).as_ref(), Some(&hash), "{typed}");
        }
        for wrong in ["", "corto", &format!("{code}A"), &code.replace('-', "ñ")] {
            assert_eq!(hash_code(wrong), None, "{wrong}");
        }
        assert_ne!(new_code().unwrap().0, code);
    }
}
