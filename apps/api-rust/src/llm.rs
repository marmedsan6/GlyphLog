//! Clientes no streaming para las funciones que consumen JSON de un LLM.

use std::{env, time::Duration};

use crate::{ai_quota::RequestBudget, error::ApiError};
use aws_sdk_bedrockruntime::{
    Client as Bedrock,
    config::http::HttpResponse,
    config::{BehaviorVersion, Credentials, Region, retry::RetryConfig, timeout::TimeoutConfig},
    error::{ProvideErrorMetadata, SdkError},
    primitives::Blob,
};
use chrono::{DateTime, Utc};
use reqwest::{Client, StatusCode, Url, header::HeaderMap};
use serde_json::{Value, json};

#[cfg(test)]
#[path = "llm_bedrock_tests.rs"]
pub(crate) mod tests;

const MAX_TOKENS: u32 = 4096;
const DEFAULT_BEDROCK_MODEL: &str = "us.anthropic.claude-haiku-4-5-20251001-v1:0";
const OPENAI_RETRIES: u32 = 2;
const OPENAI_MAX_RETRY_AFTER: f64 = 120.0;
const BEDROCK_RETRIES: u32 = 2;
/// Espera antes del primer reintento; se dobla en cada uno.
pub(crate) const SATURATED_WAIT: Duration = Duration::from_millis(500);

/// Rechazos previos a ejecutar el modelo: permisos, validación o saturación. El 408 y el 424
/// son fallos del propio modelo y pueden facturarse, igual que un 500 o un corte de red.
pub(crate) fn unbilled(status: Option<u16>) -> bool {
    matches!(status, Some(400..=499 | 503)) && !matches!(status, Some(408 | 424))
}

/// Además de los rechazos, una petición que no se pudo construir (por ejemplo, sin
/// credenciales) nunca salió del servidor.
pub(crate) fn never_ran<E>(error: &SdkError<E, HttpResponse>) -> bool {
    matches!(error, SdkError::ConstructionFailure(_)) || unbilled(http_status(error))
}

pub(crate) fn http_status<E>(error: &SdkError<E, HttpResponse>) -> Option<u16> {
    error.raw_response().map(|raw| raw.status().as_u16())
}

/// Espera y devuelve `true` si Bedrock está saturado y quedan intentos. Como esos rechazos
/// no se facturan, todos los intentos comparten la misma reserva de gasto.
pub(crate) async fn retry_saturated(
    status: Option<u16>,
    attempt: u32,
    retries: u32,
    first_wait: Duration,
) -> bool {
    let retry = attempt < retries && saturated(status);
    if retry {
        tokio::time::sleep(first_wait * 2_u32.pow(attempt)).await;
    }
    retry
}

pub(crate) fn saturated(status: Option<u16>) -> bool {
    matches!(status, Some(429 | 503))
}

/// Categorías de fallo sin el cuerpo de respuesta ni las credenciales del proveedor.
#[derive(Debug)]
pub enum LlmError {
    Quota(ApiError),
    Configuration,
    Transport,
    Http(StatusCode),
    BedrockTransport,
    BedrockSaturated,
    BedrockService(String),
    MissingField,
    MissingText,
    InvalidJson(serde_json::Error),
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Quota(_) => formatter.write_str("No se pudo reservar el gasto de GlyphAI"),
            Self::Configuration => formatter.write_str("Configuración del LLM inválida"),
            Self::Transport => formatter.write_str("Fallo de comunicación con el LLM"),
            Self::Http(status) => write!(formatter, "El LLM respondió HTTP {status}"),
            Self::BedrockTransport => formatter.write_str("Fallo de comunicación con Bedrock"),
            Self::BedrockSaturated => formatter.write_str("Bedrock está saturado"),
            Self::BedrockService(_) => formatter.write_str("Bedrock rechazó la petición"),
            Self::MissingField => formatter.write_str("Falta un campo de la respuesta del LLM"),
            Self::MissingText => formatter.write_str("La respuesta del LLM no contiene texto"),
            Self::InvalidJson(error) => write!(formatter, "JSON del LLM inválido: {error}"),
        }
    }
}

impl std::error::Error for LlmError {}

/// Cliente reutilizable. Las opciones de dominio, como el prompt y la temperatura,
/// pertenecen al servicio que consume la respuesta.
pub struct JsonLlm {
    provider: Provider,
    model: String,
}

enum Provider {
    Bedrock(Bedrock),
    OpenAi {
        client: Client,
        endpoint: Url,
        api_key: String,
    },
}

impl JsonLlm {
    pub async fn from_env() -> Result<Self, LlmError> {
        match env::var("AI_COMPLETION_PROVIDER")
            .as_deref()
            .unwrap_or("bedrock")
        {
            "bedrock" => Ok(Self::bedrock_from_env(settings_credentials()).await),
            "openai" => {
                let api_key = env::var("OPENAI_API_KEY").unwrap_or_default();
                let base_url = env::var("OPENAI_BASE_URL").unwrap_or_default();
                let model = env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into());
                let read_timeout = env::var("GLYPHLOG_OPENAI_READ_TIMEOUT_MS")
                    .ok()
                    .map(|value| value.parse::<u64>().map(Duration::from_millis))
                    .transpose()
                    .map_err(|_| LlmError::Configuration)?
                    .unwrap_or(Duration::from_secs(600));
                Self::open_ai(api_key, &base_url, model, read_timeout)
            }
            _ => Err(LlmError::Configuration),
        }
    }

    pub(crate) fn bedrock_model() -> String {
        env::var("BEDROCK_MODEL_ID").unwrap_or_else(|_| DEFAULT_BEDROCK_MODEL.into())
    }

    pub(crate) async fn bedrock_default_chain() -> Self {
        Self::bedrock_from_env(None).await
    }

    async fn bedrock_from_env(credentials: Option<Credentials>) -> Self {
        let region = env::var("BEDROCK_REGION").unwrap_or_else(|_| "us-east-1".into());
        let mut loader =
            aws_config::defaults(BehaviorVersion::latest()).region(Region::new(region));
        if let Some(credentials) = credentials {
            loader = loader.credentials_provider(credentials);
        }
        let config = loader.load().await;
        let config = aws_sdk_bedrockruntime::config::Builder::from(&config)
            // Un reintento interno podría gastar otra llamada sin reserva: solo reintentamos
            // la saturación, en `retry_saturated`.
            .retry_config(RetryConfig::disabled())
            .timeout_config(
                TimeoutConfig::builder()
                    .connect_timeout(Duration::from_secs(10))
                    .read_timeout(Duration::from_secs(25))
                    .disable_operation_timeout()
                    .disable_operation_attempt_timeout()
                    .build(),
            )
            .build();
        Self::bedrock(Bedrock::from_conf(config), Self::bedrock_model())
    }

    pub fn bedrock(client: Bedrock, model: String) -> Self {
        Self {
            provider: Provider::Bedrock(client),
            model,
        }
    }

    fn open_ai(
        api_key: String,
        base_url: &str,
        model: String,
        read_timeout: Duration,
    ) -> Result<Self, LlmError> {
        if api_key.is_empty() {
            return Err(LlmError::Configuration);
        }
        let endpoint = if base_url.is_empty() {
            "https://api.openai.com/v1"
        } else {
            base_url
        };
        let mut endpoint = Url::parse(endpoint).map_err(|_| LlmError::Configuration)?;
        let path = format!("{}/chat/completions", endpoint.path().trim_end_matches('/'));
        endpoint.set_path(&path);
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .read_timeout(read_timeout)
            // Los reintentos se cuentan en este cliente para reproducir el SDK de Python.
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| LlmError::Configuration)?;
        Ok(Self {
            provider: Provider::OpenAi {
                client,
                endpoint,
                api_key,
            },
            model,
        })
    }

    pub(crate) async fn invoke_json(
        &self,
        budget: &mut RequestBudget,
        prompt: &str,
        temperature: f64,
        system: Option<&str>,
    ) -> Result<Value, LlmError> {
        self.invoke_inner(Some(budget), prompt, temperature, system)
            .await
    }

    // Solo las pruebas del SDK contra el servidor local omiten la base de datos.
    async fn invoke_inner(
        &self,
        budget: Option<&mut RequestBudget>,
        prompt: &str,
        temperature: f64,
        system: Option<&str>,
    ) -> Result<Value, LlmError> {
        let system = system.filter(|text| !text.is_empty());
        let user = json!({"role": "user", "content": prompt});
        let envelope = match &self.provider {
            Provider::Bedrock(client) => {
                let mut body = json!({
                    "anthropic_version": "bedrock-2023-05-31",
                    "messages": [user],
                    "max_tokens": MAX_TOKENS,
                    "temperature": temperature,
                });
                if let Some(system) = system {
                    body["system"] = json!(system);
                }
                let body = body.to_string().into_bytes();
                let reservation = match budget {
                    Some(b) => Some(
                        b.reserve(&self.model, body.len(), MAX_TOKENS)
                            .await
                            .map_err(LlmError::Quota)?,
                    ),
                    #[cfg(test)]
                    None => None,
                    #[cfg(not(test))]
                    None => return Err(LlmError::Configuration),
                };
                let mut attempt = 0;
                let response = loop {
                    let error = match client
                        .invoke_model()
                        .model_id(&self.model)
                        .body(Blob::new(body.clone()))
                        .send()
                        .await
                    {
                        Ok(response) => break response,
                        Err(error) => error,
                    };
                    if retry_saturated(
                        http_status(&error),
                        attempt,
                        BEDROCK_RETRIES,
                        SATURATED_WAIT,
                    )
                    .await
                    {
                        attempt += 1;
                        continue;
                    }
                    if let Some(reservation) = &reservation
                        && never_ran(&error)
                    {
                        reservation.release().await;
                    }
                    return Err(error.as_service_error().map_or(
                        LlmError::BedrockTransport,
                        |service| {
                            LlmError::BedrockService(service.code().unwrap_or("Unknown").into())
                        },
                    ));
                };
                let response: Value = serde_json::from_slice(response.body().as_ref())
                    .map_err(LlmError::InvalidJson)?;
                if let Some(reservation) = reservation {
                    let usage = &response["usage"];
                    reservation
                        .settle(
                            usage["input_tokens"].as_i64(),
                            usage["output_tokens"].as_i64(),
                        )
                        .await;
                }
                let first = response["content"][0]
                    .as_object()
                    .ok_or(LlmError::MissingText)?;
                let text = first.get("text").ok_or(LlmError::MissingField)?;
                return match text {
                    Value::String(text) => extract_json(text),
                    // Python aplica str() al primer bloque. Un número sigue siendo JSON.
                    Value::Number(number) => extract_json(&number.to_string()),
                    _ => Err(LlmError::MissingText),
                };
            }
            Provider::OpenAi {
                client,
                endpoint,
                api_key,
            } => {
                let mut messages = Vec::with_capacity(2);
                if let Some(system) = system {
                    messages.push(json!({"role": "system", "content": system}));
                }
                messages.push(user);
                open_ai_request(
                    budget.ok_or(LlmError::Configuration)?,
                    client,
                    endpoint,
                    api_key,
                    &json!({
                        "model": self.model,
                        "messages": messages,
                        "max_tokens": MAX_TOKENS,
                        "temperature": temperature,
                    }),
                )
                .await?
            }
        };
        let choice = envelope["choices"][0]
            .as_object()
            .ok_or(LlmError::MissingField)?;
        let message = choice
            .get("message")
            .and_then(Value::as_object)
            .ok_or(LlmError::MissingField)?;
        let text = message
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default();
        extract_json(text)
    }
}

pub(crate) fn settings_credentials() -> Option<Credentials> {
    let access_key = env::var("AWS_ACCESS_KEY_ID").ok()?;
    let secret_key = env::var("AWS_SECRET_ACCESS_KEY").ok()?;
    // boto3 omite el token de sesión al recibir el par explícito desde settings.
    if access_key.is_empty() || secret_key.is_empty() {
        return None;
    }
    Some(Credentials::new(
        access_key, secret_key, None, None, "glyphlog",
    ))
}

async fn open_ai_request(
    budget: &mut RequestBudget,
    client: &Client,
    endpoint: &Url,
    api_key: &str,
    body: &Value,
) -> Result<Value, LlmError> {
    let model = body["model"].as_str().ok_or(LlmError::Configuration)?;
    let bytes = body.to_string().len();
    for attempt in 0..=OPENAI_RETRIES {
        let reservation = budget
            .reserve(model, bytes, MAX_TOKENS)
            .await
            .map_err(LlmError::Quota)?;
        let delay = match client
            .post(endpoint.clone())
            .bearer_auth(api_key)
            .json(body)
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => match response.bytes().await {
                Ok(bytes) => {
                    let response: Value =
                        serde_json::from_slice(&bytes).map_err(LlmError::InvalidJson)?;
                    let usage = &response["usage"];
                    reservation
                        .settle(
                            usage["prompt_tokens"].as_i64(),
                            usage["completion_tokens"].as_i64(),
                        )
                        .await;
                    return Ok(response);
                }
                Err(_) if attempt == OPENAI_RETRIES => return Err(LlmError::Transport),
                Err(_) => None,
            },
            Ok(response) => {
                let status = response.status();
                if unbilled(Some(status.as_u16())) {
                    reservation.release().await;
                }
                let retry_after = retry_after(response.headers());
                if attempt == OPENAI_RETRIES
                    || !should_retry(status, response.headers(), retry_after)
                {
                    return Err(LlmError::Http(status));
                }
                retry_after.filter(|seconds| *seconds > 0.0 && *seconds <= OPENAI_MAX_RETRY_AFTER)
            }
            Err(error) => {
                if error.is_connect() {
                    reservation.release().await;
                }
                if attempt == OPENAI_RETRIES {
                    return Err(LlmError::Transport);
                }
                None
            }
        };
        let seconds = delay.unwrap_or_else(|| {
            let random = f64::from(getrandom::u32().unwrap_or_default()) / f64::from(u32::MAX);
            (0.5 * f64::from(1 << attempt)) * (1.0 - 0.25 * random)
        });
        tokio::time::sleep(Duration::from_secs_f64(seconds)).await;
    }
    unreachable!("el último intento devuelve un resultado")
}

fn retry_after(headers: &HeaderMap) -> Option<f64> {
    let ms = headers
        .get("retry-after-ms")
        .and_then(|value| value.to_str().ok());
    if let Some(seconds) = ms.and_then(|value| value.trim().parse::<f64>().ok()) {
        return seconds.is_finite().then_some(seconds / 1000.0);
    }
    let value = headers.get("retry-after")?.to_str().ok()?.trim();
    let seconds = value.parse::<f64>().ok().or_else(|| {
        let until = DateTime::parse_from_rfc2822(value).ok()?;
        Some((until.timestamp_millis() - Utc::now().timestamp_millis()) as f64 / 1000.0)
    })?;
    seconds.is_finite().then_some(seconds)
}

fn should_retry(status: StatusCode, headers: &HeaderMap, after: Option<f64>) -> bool {
    if after.is_some_and(|seconds| seconds > OPENAI_MAX_RETRY_AFTER) {
        return false;
    }
    match headers
        .get("x-should-retry")
        .and_then(|value| value.to_str().ok())
    {
        Some("true") => true,
        Some("false") => false,
        _ => matches!(status.as_u16(), 408 | 409 | 429 | 500..),
    }
}

fn extract_json(text: &str) -> Result<Value, LlmError> {
    let fenced = text
        .split_once("```json")
        .or_else(|| text.split_once("```"));
    let json = if let Some((_, inner)) = fenced {
        // Python usa texto[inicio:-1] si falta el cierre, incluso si es un carácter Unicode.
        inner
            .split_once("```")
            .map_or_else(
                || {
                    inner
                        .char_indices()
                        .next_back()
                        .map_or("", |(end, _)| &inner[..end])
                },
                |(json, _)| json,
            )
            .trim()
    } else {
        text
    };
    serde_json::from_str(json).map_err(LlmError::InvalidJson)
}
