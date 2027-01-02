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
    let filename = public_filename(id);
    tokio::fs::write(Path::new(DIRECTORY).join(&filename), image)
        .await
        .map_err(|_| ApiError::Internal)?;
    Ok(filename)
}

/// El nombre de las nuevas subidas sigue siendo estable, sin publicar el UUID de la cuenta.
fn public_filename(id: Uuid) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}.webp", Sha256::digest(id.as_bytes()))
}

/// Las fotos antiguas llevan el id en el nombre. Hasta que se vuelvan a subir, en la
/// comunidad se enseña un avatar generado. La semilla tampoco lleva datos de la cuenta.
pub(crate) fn public_url(id: Uuid, filename: Option<&str>) -> String {
    let public = public_filename(id);
    if filename == Some(&public) {
        format!("/{DIRECTORY}/{public}")
    } else {
        format!(
            "https://api.dicebear.com/9.x/pixel-art/svg?seed={}",
            &public[..16]
        )
    }
}
