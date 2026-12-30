//! Imágenes de Trakt servidas desde aquí: su política prohíbe enlazarlas y pide guardarlas.
//!
//! La ruta es pública, porque una etiqueta `<img>` no puede mandar el token. Para que nadie la
//! use como almacén, cada dirección lleva una firma que solo pone la API.

use std::{io, path::PathBuf, time::Duration};

use reqwest::{Client, StatusCode, header, redirect};
use ring::hmac;

use crate::{error::ApiError, work_clients::USER_AGENT};

const DIRECTORY: &str = "uploads/catalog";
const MAX_SIZE: usize = 3 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(8);
/// Bytes de la firma que van en la dirección: 128 bits no se adivinan.
const SIGNATURE: usize = 16;
const NOT_FOUND: ApiError = ApiError::Missing("Imagen no encontrada");

#[derive(Clone)]
pub(crate) struct ImageSigner(hmac::Key);

impl ImageSigner {
    pub(crate) fn new(secret: &str) -> Self {
        // La clave de los tokens no firma imágenes directamente: se deriva otra para esto.
        let master = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
        let derived = hmac::sign(&master, b"glyphlog catalog image");
        Self(hmac::Key::new(hmac::HMAC_SHA256, derived.as_ref()))
    }

    fn signature(&self, group: &str, id: u64, name: &str) -> String {
        let tag = hmac::sign(&self.0, format!("{group}/{id}/{name}").as_bytes());
        hex::encode(&tag.as_ref()[..SIGNATURE])
    }

    pub(crate) fn path(&self, group: &str, id: u64, name: &str) -> String {
        let signature = self.signature(group, id, name);
        format!("/api/v1/external/images/{group}/{id}/{signature}/{name}.webp")
    }
}

pub(crate) struct CatalogImages {
    pub(crate) base_url: String,
    pub(crate) signer: ImageSigner,
    pub(crate) directory: PathBuf,
}

impl CatalogImages {
    pub(crate) fn new(base_url: String, signer: ImageSigner) -> Self {
        Self {
            base_url,
            signer,
            directory: DIRECTORY.into(),
        }
    }

    /// Lo guardado o, la primera vez, lo que dé Trakt.
    pub(crate) async fn load(
        &self,
        group: &str,
        id: &str,
        signature: &str,
        file: &str,
    ) -> Result<Vec<u8>, ApiError> {
        let id: u64 = id.parse().map_err(|_| NOT_FOUND)?;
        let name = match (group, file) {
            ("shows" | "movies", "poster.webp") => "poster",
            ("shows" | "movies", "fanart.webp") => "fanart",
            _ => return Err(NOT_FOUND),
        };
        // La firma no es un secreto que proteger bit a bit: solo evita pedir obras a voleo.
        if self.signer.signature(group, id, name) != signature {
            return Err(NOT_FOUND);
        }
        let path = self.directory.join(format!("{group}-{id}-{name}.webp"));
        match tokio::fs::read(&path).await {
            Ok(image) => return Ok(image),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(ApiError::Internal),
        }
        let image = self.download(group, id, name).await?;
        if let Err(error) = self.store(&path, &image).await {
            eprintln!("Imagen de catálogo sin guardar: {error}");
        }
        Ok(image)
    }

    async fn download(&self, group: &str, id: u64, name: &str) -> Result<Vec<u8>, ApiError> {
        const DOWN: ApiError = ApiError::Unavailable("El catálogo no responde");
        let http = Client::builder()
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|_| ApiError::Internal)?;
        let mut response = http
            .get(format!("{}/{group}/{id}/medium/{name}.webp", self.base_url))
            .header(header::USER_AGENT, USER_AGENT)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|_| DOWN)?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND | StatusCode::FORBIDDEN => return Err(NOT_FOUND),
            _ => return Err(DOWN),
        }
        let mut image = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| DOWN)? {
            if image.len() + chunk.len() > MAX_SIZE {
                return Err(DOWN);
            }
            image.extend_from_slice(&chunk);
        }
        // Se sirve desde nuestro dominio: tiene que ser una imagen y nada más.
        if image.starts_with(b"RIFF") && image.get(8..12) == Some(b"WEBP") {
            Ok(image)
        } else {
            Err(DOWN)
        }
    }

    /// Escribe aparte y renombra: nadie lee una imagen a medias.
    async fn store(&self, path: &std::path::Path, image: &[u8]) -> io::Result<()> {
        tokio::fs::create_dir_all(&self.directory).await?;
        let partial = self.directory.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        tokio::fs::write(&partial, image).await?;
        tokio::fs::rename(&partial, path).await
    }
}
