//! Archivos de avatar, con el nombre y la carpeta que usaba FastAPI.

use std::{ffi::OsStr, io, path::Path};

use uuid::Uuid;

use crate::error::ApiError;

pub(crate) const DIRECTORY: &str = "uploads/avatars";
pub(crate) const MAX_SIZE: usize = 2 * 1024 * 1024;

pub(crate) async fn remove(filename: &str) -> Result<(), ApiError> {
    // Los nombres persistidos son nombres de archivo. No seguir rutas fuera de uploads.
    if Path::new(filename).file_name() != Some(OsStr::new(filename)) {
        return Err(ApiError::Internal);
    }
    let path = Path::new(DIRECTORY).join(filename);
    if tokio::fs::try_exists(&path)
        .await
        .map_err(|_| ApiError::Internal)?
    {
        tokio::fs::remove_file(path)
            .await
            .map_err(|_| ApiError::Internal)?;
    }
    Ok(())
}

pub(crate) async fn store(id: Uuid, image: Vec<u8>) -> Result<String, ApiError> {
    tokio::fs::create_dir_all(DIRECTORY)
        .await
        .map_err(|error| {
            if error.kind() == io::ErrorKind::PermissionDenied {
                ApiError::AvatarPermissions
            } else {
                ApiError::Internal
            }
        })?;
    let filename = format!("{id}.webp");
    tokio::fs::write(Path::new(DIRECTORY).join(&filename), image)
        .await
        .map_err(|_| ApiError::Internal)?;
    Ok(filename)
}
