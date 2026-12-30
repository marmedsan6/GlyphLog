//! Validación y almacenamiento de portadas en el formato compartido con FastAPI.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use axum::body::Bytes;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    account_data_repository,
    auth::{self, JwtVerifier},
    entry_repository::{self, Entry},
    error::ApiError,
    rate_limit::{RateLimiter, Route},
};

pub(crate) const DIRECTORY: &str = "uploads/covers";
pub(crate) const MAX_FILE_SIZE: usize = 5 * 1024 * 1024;
const INVALID_IMAGE: &str = "Formato de imagen no válido. Usa JPG, PNG o WebP.";

pub(crate) struct PendingCover {
    url: String,
    file: Option<PathBuf>,
}

impl PendingCover {
    pub(crate) async fn save(content: Bytes) -> Result<Self, ApiError> {
        let extension = if content.starts_with(b"\xff\xd8\xff") {
            "jpg"
        } else if content.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if content.starts_with(b"RIFF") && content.get(8..12) == Some(b"WEBP") {
            "webp"
        } else {
            return Err(ApiError::Invalid(INVALID_IMAGE.into()));
        };
        if content.len() > MAX_FILE_SIZE {
            return Err(ApiError::Invalid(
                "La imagen no puede superar los 5MB.".into(),
            ));
        }

        tokio::task::spawn_blocking(move || {
            fs::create_dir_all(DIRECTORY).map_err(|error| {
                if error.kind() == io::ErrorKind::PermissionDenied {
                    ApiError::UploadPermissions
                } else {
                    ApiError::Internal
                }
            })?;
            let name = format!("{}.{extension}", Uuid::new_v4());
            let file = PathBuf::from(DIRECTORY).join(&name);
            let cover = Self {
                url: format!("/{DIRECTORY}/{name}"),
                file: Some(file.clone()),
            };
            fs::write(file, content).map_err(|_| ApiError::Internal)?;
            Ok(cover)
        })
        .await
        .map_err(|_| ApiError::Internal)?
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn keep(mut self) {
        self.file = None;
    }
}

impl Drop for PendingCover {
    fn drop(&mut self) {
        // Si falla la escritura en PostgreSQL, la petición no deja una portada huérfana.
        if let Some(path) = &self.file {
            let _ = fs::remove_file(path);
        }
    }
}

/// Las rutas de la carpeta de portadas las pone el servidor al subir un archivo. Quien
/// escribe una solo puede repetir la que ya tiene: con la de otra persona impediría que se
/// borrase su archivo.
pub(crate) async fn check_reference(
    db: &mut PgConnection,
    user: Uuid,
    url: Option<&str>,
) -> Result<(), ApiError> {
    let Some(url) = url.filter(|url| url.starts_with(&format!("/{DIRECTORY}/"))) else {
        return Ok(());
    };
    if entry_repository::owns_cover(db, user, url).await? {
        Ok(())
    } else {
        Err(ApiError::Invalid(
            "Esa portada no es de tus entradas. Sube la imagen o usa una dirección externa.".into(),
        ))
    }
}

/// Borra una portada subida a partir de la URL guardada en la entrada.
pub(crate) async fn remove(url: &str) -> Result<(), ApiError> {
    // La URL es texto del usuario: solo vale un nombre de archivo dentro de la carpeta.
    let name = url
        .strip_prefix(&format!("/{DIRECTORY}/"))
        .filter(|name| Path::new(name).file_name() == Some(OsStr::new(name)))
        .ok_or(ApiError::Internal)?;
    match tokio::fs::remove_file(Path::new(DIRECTORY).join(name)).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(ApiError::Internal),
        _ => Ok(()),
    }
}

/// Borra el archivo de una portada que su entrada ha dejado de usar. Va después de
/// confirmar el cambio, que sigue siendo válido aunque esto falle.
///
/// Sin esto el archivo seguiría siendo público y nadie sabría ya de quién era, así
/// que tampoco se iría al borrar la cuenta.
pub(crate) async fn discard(pool: &PgPool, previous: Option<String>) {
    let prefix = format!("/{DIRECTORY}/");
    let Some(url) = previous.filter(|url| url.starts_with(&prefix)) else {
        return;
    };
    let result = async {
        let mut db = pool.acquire().await?;
        let covers = std::slice::from_ref(&url);
        let in_use = account_data_repository::covers_in_use(&mut db, covers).await?;
        if in_use.is_empty() {
            remove(&url).await?;
        }
        Ok::<_, ApiError>(())
    };
    if result.await.is_err() {
        // La dirección es texto del usuario: escapada no puede abrir líneas en el registro.
        eprintln!("Portada sustituida sin borrar: {url:?}");
    }
}

pub(crate) async fn replace(
    pool: &PgPool,
    jwt: &JwtVerifier,
    uploads: &RateLimiter,
    token: &str,
    request: Result<(Uuid, Bytes), ApiError>,
) -> Result<Entry, ApiError> {
    let mut tx = pool.begin().await?;
    let user_id = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let (entry_id, content) = request?;
    uploads.check_user(Route::CoverUpload, user_id)?;
    let previous = entry_repository::lock_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?
        .cover_image;
    let cover = PendingCover::save(content).await?;
    entry_repository::update_cover(&mut tx, entry_id, user_id, cover.url()).await?;
    let entry = entry_repository::find_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    cover.keep();
    discard(pool, previous).await;
    Ok(entry)
}
