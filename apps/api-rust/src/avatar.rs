//! Conversión de avatares al formato WebP que guarda FastAPI.

use std::{
    ffi::OsStr,
    fs,
    io::{self, Cursor},
    path::Path,
};

use axum::body::Bytes;
use image::{
    AnimationDecoder, DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, ImageResult,
    codecs::webp::{WebPDecoder, WebPEncoder},
};
use uuid::Uuid;

use crate::error::ApiError;

pub(crate) const DIRECTORY: &str = "uploads/avatars";
pub(crate) const MAX_SIZE: usize = 2 * 1024 * 1024;
const INVALID_IMAGE: &str = "Formato de imagen no válido. Usa JPG, PNG o WebP.";
const INVALID_CONTENT: &str =
    "No se pudo procesar la imagen. Asegúrate de que sea un archivo válido.";
const PILLOW_WEBP_MAX_DIMENSION: u32 = 16383;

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

pub(crate) async fn save(id: Uuid, content: Bytes) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || {
        fs::create_dir_all(DIRECTORY).map_err(|error| {
            if error.kind() == io::ErrorKind::PermissionDenied {
                ApiError::AvatarPermissions
            } else {
                ApiError::Internal
            }
        })?;
        let format = if content.starts_with(b"\xff\xd8\xff") {
            ImageFormat::Jpeg
        } else if content.starts_with(b"\x89PNG\r\n\x1a\n") {
            ImageFormat::Png
        } else if content.starts_with(b"RIFF") && content.get(8..12) == Some(b"WEBP") {
            ImageFormat::WebP
        } else {
            return Err(ApiError::Invalid(INVALID_IMAGE.into()));
        };
        if content.len() > MAX_SIZE {
            return Err(ApiError::Invalid(
                "La imagen no puede superar los 2MB.".into(),
            ));
        }

        let rgb = decode(&content, format)
            .map_err(|_| ApiError::Invalid(INVALID_CONTENT.into()))?
            .into_rgb8();
        // Pillow admite decodificar imágenes que libwebp no puede volver a codificar.
        if rgb.width() > PILLOW_WEBP_MAX_DIMENSION || rgb.height() > PILLOW_WEBP_MAX_DIMENSION {
            return Err(ApiError::Internal);
        }
        let filename = format!("{id}.webp");
        let mut encoded = Vec::new();
        WebPEncoder::new_lossless(&mut encoded)
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                ExtendedColorType::Rgb8,
            )
            .map_err(|_| ApiError::Internal)?;
        fs::write(Path::new(DIRECTORY).join(&filename), encoded).map_err(|_| ApiError::Internal)?;
        Ok(filename)
    })
    .await
    .map_err(|_| ApiError::Internal)?
}

fn decode(content: &[u8], format: ImageFormat) -> ImageResult<DynamicImage> {
    if format == ImageFormat::WebP {
        let decoder = WebPDecoder::new(Cursor::new(content))?;
        if decoder.has_animation()
            && let Some(first) = decoder.into_frames().next()
        {
            // Pillow convierte solo el primer fotograma. into_rgb8 descarta alfa.
            return first.map(|frame| DynamicImage::ImageRgba8(frame.into_buffer()));
        }
    }
    image::load_from_memory_with_format(content, format)
}
