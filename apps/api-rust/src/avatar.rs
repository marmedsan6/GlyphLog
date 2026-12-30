//! Conversión de avatares al formato WebP que guarda FastAPI.

use std::{
    ffi::OsStr,
    io::{self, Cursor},
    path::Path,
};

use axum::body::Bytes;
use image::{
    AnimationDecoder, DynamicImage, ImageError, ImageFormat, ImageReader, ImageResult, Limits,
    codecs::webp::WebPDecoder,
};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::error::ApiError;

pub(crate) const DIRECTORY: &str = "uploads/avatars";
pub(crate) const MAX_SIZE: usize = 2 * 1024 * 1024;
const INVALID_IMAGE: &str = "Formato de imagen no válido. Usa JPG, PNG o WebP.";
const INVALID_CONTENT: &str =
    "No se pudo procesar la imagen. Asegúrate de que sea un archivo válido.";
const TOO_LARGE: &str = "La imagen es demasiado grande. El máximo es 4096×4096 píxeles.";
/// Pocos KB pueden declarar cientos de megapíxeles: se mira la cabecera antes de decodificar.
/// Una foto de móvil de 12 MP (4032×3024) entra; la web además la reduce antes de subirla.
const MAX_DIMENSION: u32 = 4096;
/// 4096×4096 RGBA son 64 MiB; el resto es margen para los búferes del decodificador.
const MAX_DECODE_ALLOC: u64 = 96 * 1024 * 1024;

/// Cada codificación ocupa un núcleo y cientos de MiB: como mucho dos a la vez.
pub(crate) static ENCODERS: Semaphore = Semaphore::const_new(2);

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

/// Valida la imagen y la convierte a WebP. No toca la base de datos ni el disco, para que
/// quien llame no retenga una conexión mientras tanto.
pub(crate) async fn encode(content: Bytes) -> Result<Vec<u8>, ApiError> {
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

    let turn = ENCODERS.acquire().await.map_err(|_| ApiError::Internal)?;
    tokio::task::spawn_blocking(move || {
        // El turno se libera al acabar el trabajo, aunque la petición se corte antes.
        let _turn = turn;
        let rgb = decode(&content, format)
            .map_err(|error| match error {
                ImageError::Limits(_) => ApiError::Invalid(TOO_LARGE.into()),
                _ => ApiError::Invalid(INVALID_CONTENT.into()),
            })?
            .into_rgb8();
        Ok(encode_lossy(&rgb)?.to_vec())
    })
    .await
    .map_err(|_| ApiError::Internal)?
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

/// Codifica con libwebp, la misma librería que usa Pillow, con `quality=85, method=6`.
///
/// `image` solo codifica WebP sin pérdida. Como el avatar conserva las dimensiones
/// originales, una foto sin pérdida ocuparía varias veces más que la de FastAPI.
fn encode_lossy(rgb: &image::RgbImage) -> Result<webp::WebPMemory, ApiError> {
    let mut config = webp::WebPConfig::new().map_err(|()| ApiError::Internal)?;
    config.quality = 85.0;
    config.method = 6;
    webp::Encoder::from_rgb(rgb.as_raw(), rgb.width(), rgb.height())
        .encode_advanced(&config)
        .map_err(|_| ApiError::Internal)
}

fn decode(content: &[u8], format: ImageFormat) -> ImageResult<DynamicImage> {
    let reader = || ImageReader::with_format(Cursor::new(content), format);
    let (width, height) = reader().into_dimensions()?;
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(ImageError::Limits(image::error::LimitError::from_kind(
            image::error::LimitErrorKind::DimensionError,
        )));
    }
    if format == ImageFormat::WebP {
        let decoder = WebPDecoder::new(Cursor::new(content))?;
        if decoder.has_animation()
            && let Some(first) = decoder.into_frames().next()
        {
            // Pillow convierte solo el primer fotograma. into_rgb8 descarta alfa.
            return first.map(|frame| DynamicImage::ImageRgba8(frame.into_buffer()));
        }
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    let mut reader = reader();
    reader.limits(limits);
    reader.decode()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_lossy_webp_like_pillow() {
        let rgb =
            image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([x as u8 * 4, y as u8 * 5, 90]));
        let encoded = encode_lossy(&rgb).unwrap();
        // "VP8 " es el bitstream con pérdida; "VP8L" sería el sin pérdida.
        assert_eq!(&encoded[0..4], b"RIFF");
        assert_eq!(&encoded[12..16], b"VP8 ");
        let decoded = image::load_from_memory_with_format(&encoded, ImageFormat::WebP).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 48));
    }
}
