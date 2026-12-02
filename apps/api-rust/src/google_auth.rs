//! Verifica tokens de Google con las claves públicas del proveedor.

use std::time::{Duration, Instant};

use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use reqwest::{Client, header};
use serde::Deserialize;
use tokio::sync::Mutex;

use crate::error::ApiError;

pub(crate) const DEFAULT_JWKS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";
pub(crate) const INVALID_GOOGLE_TOKEN: ApiError =
    ApiError::Unauthorized("Token de Google inválido o expirado");
const CLOCK_SKEW: u64 = 10;

pub(crate) struct GoogleIdentity {
    pub(crate) email: String,
    pub(crate) sub: String,
}

#[derive(Deserialize)]
struct GoogleClaims {
    // google-auth espera una audiencia escalar. jsonwebtoken admite listas por defecto.
    #[serde(rename = "aud")]
    _audience: String,
    email: Option<String>,
    sub: Option<String>,
    iat: i64,
    #[serde(default)]
    email_verified: bool,
}

pub(crate) struct GoogleVerifier {
    client_id: String,
    url: String,
    client: Client,
    cache: Mutex<Option<CachedKeys>>,
}

struct CachedKeys {
    keys: JwkSet,
    loaded: Instant,
    ttl: Duration,
}

impl GoogleVerifier {
    pub(crate) fn new(client_id: String, url: String) -> Self {
        Self {
            client_id,
            url,
            client: Client::new(),
            cache: Mutex::new(None),
        }
    }

    pub(crate) async fn verify(&self, token: &str) -> Result<GoogleIdentity, ApiError> {
        if self.client_id.is_empty() {
            return Err(ApiError::Unavailable(
                "Login con Google no está disponible en este momento",
            ));
        }
        let header = decode_header(token).map_err(|_| INVALID_GOOGLE_TOKEN)?;
        let kid = header
            .kid
            .filter(|kid| !kid.is_empty())
            .ok_or(INVALID_GOOGLE_TOKEN)?;
        if header.alg != Algorithm::RS256 {
            return Err(INVALID_GOOGLE_TOKEN);
        }
        let key = self.key(&kid).await?;
        let mut rules = Validation::new(Algorithm::RS256);
        rules.set_audience(&[&self.client_id]);
        rules.set_issuer(&["accounts.google.com", "https://accounts.google.com"]);
        rules.set_required_spec_claims(&["exp", "iss", "aud"]);
        rules.leeway = CLOCK_SKEW;
        let claims = decode::<GoogleClaims>(token, &key, &rules)
            .map_err(|_| INVALID_GOOGLE_TOKEN)?
            .claims;
        if claims.iat > Utc::now().timestamp() + CLOCK_SKEW as i64 {
            return Err(INVALID_GOOGLE_TOKEN);
        }
        if !claims.email_verified {
            return Err(ApiError::Unauthorized(
                "El email de la cuenta Google no está verificado",
            ));
        }
        let email = claims
            .email
            .filter(|email| !email.is_empty())
            .ok_or(INVALID_GOOGLE_TOKEN)?;
        let sub = claims
            .sub
            .filter(|sub| !sub.is_empty())
            .ok_or(INVALID_GOOGLE_TOKEN)?;
        Ok(GoogleIdentity { email, sub })
    }

    async fn key(&self, kid: &str) -> Result<DecodingKey, ApiError> {
        // El mutex asíncrono evita varias descargas cuando expira la misma caché.
        let mut cache = self.cache.lock().await;
        if let Some(keys) = cache.as_ref()
            && keys.loaded.elapsed() < keys.ttl
        {
            if let Some(key) = keys.keys.find(kid) {
                return DecodingKey::from_jwk(key).map_err(|_| INVALID_GOOGLE_TOKEN);
            }
            // Una rotación puede introducir un kid nuevo antes del vencimiento.
            if keys.loaded.elapsed() < Duration::from_secs(30) {
                return Err(INVALID_GOOGLE_TOKEN);
            }
        }
        let response = self
            .client
            .get(&self.url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| ApiError::Internal)?;
        let ttl = cache_ttl(response.headers());
        let keys = response.json().await.map_err(|_| ApiError::Internal)?;
        let keys = cache.insert(CachedKeys {
            keys,
            loaded: Instant::now(),
            ttl,
        });
        let key = keys.keys.find(kid).ok_or(INVALID_GOOGLE_TOKEN)?;
        DecodingKey::from_jwk(key).map_err(|_| INVALID_GOOGLE_TOKEN)
    }
}

fn cache_ttl(headers: &header::HeaderMap) -> Duration {
    let directives = headers
        .get_all(header::CACHE_CONTROL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(',').map(str::trim));
    let mut max_age = 300_u64;
    for directive in directives {
        if matches!(directive, "no-cache" | "no-store") {
            return Duration::ZERO;
        }
        if let Some(age) = directive
            .strip_prefix("max-age=")
            .and_then(|value| value.parse::<u64>().ok())
        {
            max_age = age;
        }
    }
    let age = headers
        .get(header::AGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or_default();
    Duration::from_secs(max_age.saturating_sub(age))
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use axum::{Router, routing::get};
    use base64::{
        Engine,
        engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    };
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::{Value, json};

    use super::*;

    fn signed_token(claims: &Value) -> String {
        let pem = include_str!("../tests/fixtures/google-test-only.pem.fixture");
        let base64: String = pem
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .collect();
        let key = EncodingKey::from_rsa_der(&STANDARD.decode(base64).unwrap());
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("fixture".to_owned());
        encode(&header, claims, &key).unwrap()
    }

    async fn verifier() -> (GoogleVerifier, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let app = Router::new().route(
            "/keys",
            get({
                let count = count.clone();
                move || async move {
                    count.fetch_add(1, Ordering::Relaxed);
                    (
                        [(header::CACHE_CONTROL, "public, max-age=600")],
                        include_str!("../tests/fixtures/google-test-jwks.json"),
                    )
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/keys", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (GoogleVerifier::new("client-fixture".into(), url), count)
    }

    fn claims() -> Value {
        let now = Utc::now().timestamp();
        json!({
            "iss": "https://accounts.google.com", "aud": "client-fixture",
            "iat": now, "exp": now + 60,
            "email": "test@example.com", "sub": "google-user-fixture", "email_verified": true
        })
    }

    #[tokio::test]
    async fn verifies_rs256_and_reuses_cached_keys() {
        let (verifier, count) = verifier().await;
        let claims = claims();
        let valid = signed_token(&claims);
        for _ in 0..2 {
            let identity = verifier.verify(&valid).await.ok().unwrap();
            assert_eq!(identity.email, "test@example.com");
            assert_eq!(identity.sub, "google-user-fixture");
        }
        let (payload, signature) = valid.rsplit_once('.').unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(signature).unwrap();
        bytes[0] ^= 1;
        let invalid = format!("{payload}.{}", URL_SAFE_NO_PAD.encode(bytes));
        assert!(matches!(
            verifier.verify(&invalid).await,
            Err(ApiError::Unauthorized(_))
        ));
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn rejects_invalid_google_audience_expiry_and_issuer() {
        let (verifier, _) = verifier().await;
        for (claim, value) in [
            ("aud", json!("another-client")),
            ("aud", json!(["client-fixture"])),
            ("exp", json!(Utc::now().timestamp() - 60)),
            ("iss", json!("https://example.com")),
            ("iat", json!(Utc::now().timestamp() + 60)),
        ] {
            let mut mutated = claims();
            mutated[claim] = value;
            assert!(
                matches!(
                    verifier.verify(&signed_token(&mutated)).await,
                    Err(ApiError::Unauthorized(
                        "Token de Google inválido o expirado"
                    ))
                ),
                "{claim}"
            );
        }
    }
}
