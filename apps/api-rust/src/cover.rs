//! Validación y almacenamiento de portadas en el formato compartido con FastAPI.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use axum::body::Bytes;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    entry_repository::{self, Entry},
    error::ApiError,
};

pub(crate) const DIRECTORY: &str = "uploads/covers";
const MAX_FILE_SIZE: usize = 5 * 1024 * 1024;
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

pub(crate) async fn replace(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(Uuid, Bytes), ApiError>,
) -> Result<Entry, ApiError> {
    let mut tx = pool.begin().await?;
    let user_id = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let (entry_id, content) = request?;
    entry_repository::lock_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let cover = PendingCover::save(content).await?;
    entry_repository::update_cover(&mut tx, entry_id, user_id, cover.url()).await?;
    let entry = entry_repository::find_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    cover.keep();
    Ok(entry)
}
