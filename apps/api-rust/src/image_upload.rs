//! Conversión de las imágenes subidas (avatares y portadas) al WebP que se publica.
//!
//! Lo que se guarda nunca es el archivo recibido: se decodifica y se vuelve a codificar. Así no
//! se publica nada que no sea una imagen, ni los metadatos de la foto (GPS, cámara, fecha).

use std::io::Cursor;

use axum::body::Bytes;
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader,
    ImageResult, Limits, codecs::webp::WebPDecoder, metadata::Orientation,
};
use tokio::sync::Semaphore;

use crate::{collection_turn, error::ApiError};

const INVALID_IMAGE: &str = "Formato de imagen no válido. Usa JPG, PNG o WebP.";
const INVALID_CONTENT: &str =
    "No se pudo procesar la imagen. Asegúrate de que sea un archivo válido.";
const TOO_LARGE: &str = "La imagen es demasiado grande. El máximo es 4096×4096 píxeles.";
/// Pocos KB pueden declarar cientos de megapíxeles: se mira la cabecera antes de decodificar.
/// Una foto de móvil de 12 MP (4032×3024) entra; la web además la reduce antes de subirla.
const MAX_DIMENSION: u32 = 4096;
/// 4096×4096 RGBA son 64 MiB; el resto es margen para los búferes del decodificador.
const MAX_DECODE_ALLOC: u64 = 96 * 1024 * 1024;

/// Cada codificación ocupa un núcleo y cientos de MiB: como mucho dos a la vez, sumando
/// avatares y portadas.
pub(crate) static ENCODERS: Semaphore = Semaphore::const_new(2);

/// Lado mayor de una portada publicada, el mismo al que las reduce la web. Con transparencia,
/// libwebp ocupa unos 650 MiB para codificar 4096×4096: sin reducirla no cabría en la API.
const MAX_COVER_SIDE: u32 = 1600;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Purpose {
    /// Conserva las dimensiones y pierde la transparencia, como en FastAPI.
    Avatar,
    /// Conserva la transparencia y se reduce a `MAX_COVER_SIDE`.
    Cover,
}

/// Valida la imagen y la convierte a WebP. No toca la base de datos ni el disco, para que
/// quien llame no retenga una conexión mientras tanto.
pub(crate) async fn encode(
    content: Bytes,
    max_size: usize,
    purpose: Purpose,
) -> Result<Vec<u8>, ApiError> {
    let format = if content.starts_with(b"\xff\xd8\xff") {
        ImageFormat::Jpeg
    } else if content.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if content.starts_with(b"RIFF") && content.get(8..12) == Some(b"WEBP") {
        ImageFormat::WebP
    } else {
        return Err(ApiError::Invalid(INVALID_IMAGE.into()));
    };
    if content.len() > max_size {
        return Err(ApiError::Invalid(format!(
            "La imagen no puede superar los {}MB.",
            max_size / (1024 * 1024)
        )));
    }

    // Con plazo: mientras espera, la petición retiene su parte del presupuesto de cuerpos.
    let turn = collection_turn::take(&ENCODERS).await?;
    tokio::task::spawn_blocking(move || {
        // El turno se libera al acabar el trabajo, aunque la petición se corte antes.
        let _turn = turn;
        let image = decode(&content, format, purpose).map_err(|error| match error {
            ImageError::Limits(_) => ApiError::Invalid(TOO_LARGE.into()),
            _ => ApiError::Invalid(INVALID_CONTENT.into()),
        })?;
        drop(content);
        Ok(encode_lossy(image, purpose)?.to_vec())
    })
    .await
    .map_err(|_| ApiError::Internal)?
}

/// Codifica con libwebp, la misma librería que usa Pillow, con `quality=85, method=6`.
///
/// `image` solo codifica WebP sin pérdida. Una foto sin pérdida ocuparía varias veces más
/// que la de FastAPI.
fn encode_lossy(image: DynamicImage, purpose: Purpose) -> Result<webp::WebPMemory, ApiError> {
    let mut config = webp::WebPConfig::new().map_err(|()| ApiError::Internal)?;
    config.quality = 85.0;
    config.method = 6;
    let (width, height) = (image.width(), image.height());
    let encoded = if purpose == Purpose::Cover && image.color().has_alpha() {
        let pixels = image.into_rgba8();
        webp::Encoder::from_rgba(pixels.as_raw(), width, height).encode_advanced(&config)
    } else {
        let pixels = image.into_rgb8();
        webp::Encoder::from_rgb(pixels.as_raw(), width, height).encode_advanced(&config)
    };
    encoded.map_err(|_| ApiError::Internal)
}

/// Decodifica con la foto ya girada: la orientación va en los metadatos, que se pierden.
fn decode(content: &[u8], format: ImageFormat, purpose: Purpose) -> ImageResult<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    let mut reader = ImageReader::with_format(Cursor::new(content), format);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(ImageError::Limits(image::error::LimitError::from_kind(
            image::error::LimitErrorKind::DimensionError,
        )));
    }
    // Unos metadatos estropeados no invalidan la foto.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let first_frame = if format == ImageFormat::WebP {
        let animation = WebPDecoder::new(Cursor::new(content))?;
        // Pillow convierte solo el primer fotograma.
        animation
            .has_animation()
            .then(|| animation.into_frames().next())
            .flatten()
    } else {
        None
    };
    let mut image = if let Some(frame) = first_frame {
        DynamicImage::ImageRgba8(frame?.into_buffer())
    } else {
        // Lo mismo que `ImageReader::decode`: el resultado también cuenta para el límite.
        limits.reserve(decoder.total_bytes())?;
        decoder.set_limits(limits)?;
        DynamicImage::from_decoder(decoder)?
    };
    if purpose == Purpose::Cover && image.width().max(image.height()) > MAX_COVER_SIDE {
        image = image.thumbnail(MAX_COVER_SIDE, MAX_COVER_SIDE);
    }
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use image::{ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage, codecs::jpeg::JpegEncoder};

    use super::*;

    const MAX: usize = 5 * 1024 * 1024;

    /// Mitad izquierda roja y derecha azul, con EXIF: orientación y un texto que hace de GPS.
    fn photo(orientation: u8) -> Vec<u8> {
        let mut exif = b"II*\0\x08\0\0\0\x02\0".to_vec();
        exif.extend_from_slice(&[0x0e, 0x01, 2, 0, 15, 0, 0, 0, 38, 0, 0, 0]);
        exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, orientation, 0, 0, 0]);
        exif.extend_from_slice(&[0; 4]);
        exif.extend_from_slice(b"GPS-DE-MI-CASA\0");
        let pixels = RgbImage::from_fn(64, 32, |x, _| {
            Rgb(if x < 32 { [255, 0, 0] } else { [0, 0, 255] })
        });
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 95);
        encoder.set_exif_metadata(exif).unwrap();
        encoder.encode_image(&pixels).unwrap();
        bytes
    }

    fn published(webp: &[u8]) -> DynamicImage {
        image::load_from_memory_with_format(webp, ImageFormat::WebP).unwrap()
    }

    #[tokio::test]
    async fn una_foto_se_publica_girada_y_sin_metadatos() {
        let photo = photo(6);
        let marker = b"GPS-DE-MI-CASA";
        assert!(photo.windows(marker.len()).any(|part| part == marker));

        let webp = encode(photo.into(), MAX, Purpose::Cover).await.unwrap();

        for secret in [&marker[..], b"EXIF", b"Exif", b"XMP ", b"ICCP"] {
            assert!(!webp.windows(secret.len()).any(|part| part == secret));
        }
        // Orientación 6: se gira 90° a la derecha, así que lo de la izquierda queda arriba.
        let image = published(&webp).into_rgb8();
        assert_eq!(image.dimensions(), (32, 64));
        let (top, bottom) = (image.get_pixel(16, 8), image.get_pixel(16, 56));
        assert!(top[0] > 200 && top[2] < 60, "{top:?}");
        assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
    }

    #[tokio::test]
    async fn una_firma_sin_imagen_detras_se_rechaza() {
        for signature in [
            &b"\x89PNG\r\n\x1a\n"[..],
            b"\xff\xd8\xff\xe0",
            b"RIFF\0\0\0\0WEBP",
        ] {
            let mut fake = signature.to_vec();
            fake.extend_from_slice(b"<html><script>alert(1)</script></html>");
            let result = encode(fake.into(), MAX, Purpose::Cover).await;
            assert!(
                matches!(&result, Err(ApiError::Invalid(detail)) if detail == INVALID_CONTENT),
                "{result:?}"
            );
        }
    }

    #[tokio::test]
    async fn la_transparencia_se_conserva_solo_si_se_pide() {
        let pixels = RgbaImage::from_pixel(16, 16, Rgba([0, 200, 0, 0]));
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&pixels, 16, 16, image::ExtendedColorType::Rgba8)
            .unwrap();
        let png = Bytes::from(png);
        let kept = encode(png.clone(), MAX, Purpose::Cover).await.unwrap();
        assert_eq!(published(&kept).into_rgba8().get_pixel(8, 8)[3], 0);
        let flat = encode(png, MAX, Purpose::Avatar).await.unwrap();
        assert!(!published(&flat).color().has_alpha());
    }

    #[tokio::test]
    async fn una_portada_grande_se_reduce_y_un_avatar_no() {
        let mut png = Vec::new();
        RgbImage::new(3200, 100)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let png = Bytes::from(png);
        for (purpose, size) in [(Purpose::Cover, (1600, 50)), (Purpose::Avatar, (3200, 100))] {
            let image = published(&encode(png.clone(), MAX, purpose).await.unwrap());
            assert_eq!((image.width(), image.height()), size);
        }
    }

    #[test]
    fn encodes_lossy_webp_like_pillow() {
        let rgb = RgbImage::from_fn(64, 48, |x, y| Rgb([x as u8 * 4, y as u8 * 5, 90]));
        let encoded = encode_lossy(rgb.into(), Purpose::Avatar).unwrap();
        // "VP8 " es el bitstream con pérdida; "VP8L" sería el sin pérdida.
        assert_eq!(&encoded[0..4], b"RIFF");
        assert_eq!(&encoded[12..16], b"VP8 ");
        let decoded = published(&encoded);
        assert_eq!((decoded.width(), decoded.height()), (64, 48));
    }
}
