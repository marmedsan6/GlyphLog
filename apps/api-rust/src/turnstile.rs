//! Solo el servidor puede canjear la prueba de cada acción, una vez.
use crate::error::ApiError;
use serde::Deserialize;
use std::time::Duration;

pub(crate) struct Turnstile {
    client: reqwest::Client,
    secret: String,
    hostname: String,
    url: String,
}

#[derive(Deserialize)]
struct Verification {
    success: bool,
    hostname: Option<String>,
    action: Option<String>,
}

const UNAVAILABLE: ApiError =
    ApiError::Unavailable("No se pudo comprobar el captcha con Cloudflare. Inténtalo de nuevo.");
const INVALID: ApiError = ApiError::BadRequest("Completa de nuevo la comprobación de Cloudflare.");

impl Turnstile {
    pub(crate) fn new(secret: String, hostname: String, url: String) -> Self {
        Self {
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("Cliente HTTPS de Turnstile"),
            secret,
            hostname,
            url,
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        !self.secret.is_empty()
    }
    pub(crate) async fn check(&self, token: Option<&str>, action: &str) -> Result<(), ApiError> {
        if self.secret.is_empty() {
            return Ok(());
        }
        let token = token
            .filter(|s| !s.trim().is_empty() && s.len() <= 2048)
            .ok_or(INVALID)?;
        let result = self
            .client
            .post(&self.url)
            .timeout(Duration::from_secs(5))
            .form(&[("secret", self.secret.as_str()), ("response", token)])
            .send()
            .await
            .map_err(|_| UNAVAILABLE)?;
        if !result.status().is_success() {
            return Err(UNAVAILABLE);
        }
        let check: Verification = result.json().await.map_err(|_| UNAVAILABLE)?;
        // La clave pública de pruebas de éxito devuelve example.com sin action.
        let expected = if self.secret == "1x0000000000000000000000000000000AA" {
            ("example.com", None)
        } else {
            (self.hostname.as_str(), Some(action))
        };
        if !check.success
            || (check.hostname.as_deref(), check.action.as_deref())
                != (Some(expected.0), expected.1)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
