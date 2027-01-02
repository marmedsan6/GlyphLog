//! Validación de cuerpos de cuenta con los mensajes que expone FastAPI.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::error::ApiError;

const INVALID_EMAIL: &str = "Value error, El formato del email no es válido";

#[derive(utoipa::ToSchema)]
#[schema(as = LoginRequest)]
pub(crate) struct Credentials {
    pub(crate) captcha_token: Option<String>,
    #[schema(format = Email)]
    pub(crate) email: String,
    pub(crate) password: String,
}

impl Credentials {
    pub(crate) fn parse(value: Value, register: bool) -> Result<Self, ApiError> {
        let fields = body_object(&value)?;
        let email =
            field(fields, "email").and_then(|email| normalize_email(email).ok_or(INVALID_EMAIL));
        let password = field(fields, "password").and_then(|password| {
            if register {
                validate_password(password)?;
            }
            Ok(password)
        });
        let (email, password) = combine(email, password)?;
        Ok(Self {
            email,
            password: password.to_owned(),
            captcha_token: value
                .get("captcha_token")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

/// Recuperar la cuenta con el código, sin sesión.
#[derive(utoipa::ToSchema)]
pub(crate) struct RecoverRequest {
    #[schema(format = Email)]
    pub(crate) email: String,
    /// Se aceptan minúsculas, espacios y guiones.
    #[schema(rename = "recovery_code")]
    pub(crate) code: String,
    #[schema(min_length = 8, max_length = 128)]
    pub(crate) new_password: String,
}

impl RecoverRequest {
    pub(crate) fn parse(value: Value) -> Result<Self, ApiError> {
        let fields = body_object(&value)?;
        // Un correo mal escrito no puede tener cuenta: sigue adelante y recibe la misma
        // respuesta que cualquier otro que no coincida.
        let email = field(fields, "email")
            .map(|email| normalize_email(email).unwrap_or_else(|| email.to_owned()));
        let (email, code) = combine(email, field(fields, "recovery_code"))?;
        Ok(Self {
            email,
            code: code.to_owned(),
            new_password: new_password(fields)?,
        })
    }
}

#[derive(utoipa::ToSchema)]
pub(crate) struct PasswordChange {
    pub(crate) current_password: String,
    #[schema(min_length = 8, max_length = 128)]
    pub(crate) new_password: String,
}

impl PasswordChange {
    pub(crate) fn parse(value: Value) -> Result<Self, ApiError> {
        Ok(Self {
            new_password: new_password(body_object(&value)?)?,
            current_password: PasswordConfirmation::parse(value)?.current_password,
        })
    }
}

#[derive(utoipa::ToSchema)]
pub(crate) struct PasswordConfirmation {
    pub(crate) current_password: String,
}

impl PasswordConfirmation {
    pub(crate) fn parse(value: Value) -> Result<Self, ApiError> {
        let current_password = field(body_object(&value)?, "current_password")
            .map_err(|detail| ApiError::Invalid(detail.into()))?
            .to_owned();
        Ok(Self { current_password })
    }
}

/// Lo que hay que escribir para borrar la cuenta.
#[derive(utoipa::ToSchema)]
pub(crate) struct AccountDeletion {
    #[schema(pattern = "^BORRAR$")]
    #[allow(dead_code)]
    confirmation: String,
}

impl AccountDeletion {
    pub(crate) fn check(value: &Value) -> Result<(), ApiError> {
        match field(body_object(value)?, "confirmation") {
            Ok("BORRAR") => Ok(()),
            _ => Err(ApiError::Invalid(
                "Escribe BORRAR para confirmar que quieres eliminar la cuenta".into(),
            )),
        }
    }
}

pub(crate) fn new_password(fields: &Map<String, Value>) -> Result<String, ApiError> {
    field(fields, "new_password")
        .and_then(|password| validate_password(password).map(|()| password.to_owned()))
        .map_err(|detail| ApiError::Invalid(detail.into()))
}

#[derive(utoipa::ToSchema)]
#[schema(as = ActivateDeviceRequest)]
pub(crate) struct Activation {
    #[schema(rename = "pairing_code", min_length = 6, max_length = 10)]
    pub(crate) code: String,
    #[schema(rename = "device_name", min_length = 1, max_length = 50)]
    pub(crate) name: String,
}

/// Nombre del token de asistente (MCP) que el usuario crea desde la web.
#[derive(utoipa::ToSchema)]
pub(crate) struct AssistantTokenRequest {
    /// Longitud tras eliminar los espacios de los extremos.
    #[schema(
        rename = "device_name",
        min_length = 1,
        max_length = 50,
        pattern = r"\S"
    )]
    pub(crate) name: String,
}

impl AssistantTokenRequest {
    pub(crate) fn parse(value: Value) -> Result<Self, ApiError> {
        let fields = body_object(&value)?;
        let name = field(fields, "device_name")
            .and_then(|name| {
                length(
                    trim_python(name),
                    1,
                    50,
                    "String should have at least 1 character",
                    "String should have at most 50 characters",
                )
            })
            .map_err(|detail| ApiError::Invalid(detail.into()))?;
        Ok(Self {
            name: name.to_owned(),
        })
    }
}

impl Activation {
    pub(crate) fn parse(value: Value) -> Result<Self, ApiError> {
        let fields = body_object(&value)?;
        let code = field(fields, "pairing_code").and_then(|code| {
            length(
                code,
                6,
                10,
                "String should have at least 6 characters",
                "String should have at most 10 characters",
            )
        });
        let name = field(fields, "device_name").and_then(|name| {
            length(
                name,
                1,
                50,
                "String should have at least 1 character",
                "String should have at most 50 characters",
            )
        });
        let (code, name) = combine(code, name)?;
        Ok(Self {
            code: code.to_uppercase(),
            name: trim_python(name).to_owned(),
        })
    }
}

pub(crate) fn google_token(value: Value) -> Result<String, ApiError> {
    field(body_object(&value)?, "id_token")
        .map(str::to_owned)
        .map_err(|detail| ApiError::Invalid(detail.into()))
}

pub(crate) fn body_object(value: &Value) -> Result<&Map<String, Value>, ApiError> {
    value.as_object().ok_or_else(|| {
        let message = if value.is_null() {
            "Field required"
        } else {
            "Input should be a valid dictionary or object to extract fields from"
        };
        ApiError::Invalid(message.into())
    })
}

pub(crate) fn device_uuid(raw: &str) -> Result<Uuid, ApiError> {
    let parse = || -> Result<Uuid, String> {
        let (value, offset) = if let Some(value) = raw.strip_prefix("urn:uuid:") {
            (value, 9)
        } else if let Some(value) = raw
            .strip_prefix('{')
            .and_then(|value| value.strip_suffix('}'))
        {
            (value, 1)
        } else {
            (raw, 0)
        };
        // Pydantic usa índices de carácter desde 1. uuid usa desplazamientos desde 0.
        if let Some((index, c)) = value
            .char_indices()
            .find(|&(_, c)| c != '-' && !c.is_ascii_hexdigit())
        {
            return Err(format!(
                "invalid character: found `{c}` at {}",
                offset + index + 1
            ));
        }
        if offset == 0 && !value.contains('-') {
            if value.len() != 32 {
                return Err(format!(
                    "invalid length: expected length 32 for simple format, found {}",
                    value.len()
                ));
            }
        } else {
            let count = value.split('-').count();
            if count != 5 {
                return Err(format!("invalid group count: expected 5, found {count}"));
            }
            for (index, (group, length)) in value.split('-').zip([8, 4, 4, 4, 12]).enumerate() {
                if group.len() != length {
                    return Err(format!(
                        "invalid group length in group {index}: expected {length}, found {}",
                        group.len()
                    ));
                }
            }
        }
        Uuid::parse_str(value).map_err(|error| error.to_string())
    };
    parse().map_err(|detail| ApiError::Invalid(format!("Input should be a valid UUID, {detail}")))
}

fn field<'a>(fields: &'a Map<String, Value>, name: &str) -> Result<&'a str, &'static str> {
    fields
        .get(name)
        .ok_or("Field required")?
        .as_str()
        .ok_or("Input should be a valid string")
}

fn combine<A, B>(left: Result<A, &str>, right: Result<B, &str>) -> Result<(A, B), ApiError> {
    match (left, right) {
        (Ok(left), Ok(right)) => Ok((left, right)),
        (Err(left), Err(right)) => Err(ApiError::Invalid(format!("{left}; {right}"))),
        (Err(detail), _) | (_, Err(detail)) => Err(ApiError::Invalid(detail.into())),
    }
}

fn length<'a>(
    value: &'a str,
    min: usize,
    max: usize,
    too_short: &'static str,
    too_long: &'static str,
) -> Result<&'a str, &'static str> {
    let size = value.chars().count();
    if size < min {
        Err(too_short)
    } else if size > max {
        Err(too_long)
    } else {
        Ok(value)
    }
}

fn validate_password(password: &str) -> Result<(), &'static str> {
    if trim_python(password).is_empty() {
        return Err("Value error, La contraseña no puede contener solo espacios");
    }
    length(
        password,
        8,
        128,
        "Value error, La contraseña debe tener al menos 8 caracteres",
        "Value error, La contraseña no puede superar los 128 caracteres",
    )?;
    Ok(())
}

pub(crate) fn trim_python(value: &str) -> &str {
    value.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{001c}'..='\u{001f}'))
}

pub(crate) fn normalize_email(email: &str) -> Option<String> {
    static UNSAFE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{Z}\p{C}]|\A\p{M}").unwrap());

    let email = trim_python(email).to_lowercase();
    let (local, domain) = email.split_once('@')?;
    if email.len() > 254 || !valid_local(local, &UNSAFE) || UNSAFE.is_match(domain) {
        return None;
    }
    let local: String = local.nfc().collect();
    if !valid_local(&local, &UNSAFE) {
        return None;
    }
    let ascii = idna::domain_to_ascii_strict(domain).ok()?;
    let (labels, tld) = ascii.rsplit_once('.')?;
    if !tld.ends_with(|c: char| c.is_ascii_alphabetic())
        || matches!(
            tld,
            "arpa" | "invalid" | "local" | "localhost" | "onion" | "test"
        )
        || labels.split('.').any(str::is_empty)
        || !ascii
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
        || local.len() + 1 + ascii.len() > 254
    {
        return None;
    }
    // email-validator devuelve el dominio Unicode, incluso si se recibió en punycode.
    let (domain, status) = idna::domain_to_unicode(&ascii);
    status.ok()?;
    let normalized = format!("{local}@{domain}");
    (normalized.len() <= 254).then_some(normalized)
}

fn valid_local(local: &str, unsafe_character: &Regex) -> bool {
    local.chars().count() <= 64
        && !unsafe_character.is_match(local)
        && local.split('.').all(|atom| !atom.is_empty())
        && local.bytes().all(|c| {
            !c.is_ascii() || c.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&c)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_token_name_is_trimmed_and_bounded() {
        let parsed =
            AssistantTokenRequest::parse(serde_json::json!({"device_name": "  Claude Code  "}));
        assert_eq!(
            parsed.ok().map(|request| request.name).as_deref(),
            Some("Claude Code")
        );

        for invalid in [
            serde_json::json!({}),
            serde_json::json!({"device_name": "   "}),
            serde_json::json!({"device_name": 7}),
            serde_json::json!({"device_name": "x".repeat(51)}),
        ] {
            assert!(AssistantTokenRequest::parse(invalid).is_err());
        }
    }

    #[test]
    fn normalizes_unicode_email_and_rejects_reserved_domains() {
        assert_eq!(
            normalize_email(" U\u{0308}SER@XN--BCHER-KVA.DE "),
            Some("üser@bücher.de".into())
        );
        for invalid in [
            "a..b@example.com",
            "x@example.test",
            "x@domain",
            "x@example.123",
            "x@foo_bar.com",
        ] {
            assert_eq!(normalize_email(invalid), None);
        }
    }

    #[test]
    fn credentials_are_validated_and_the_email_is_lowercased() {
        let parse = |email: &str, password: &str| {
            Credentials::parse(
                serde_json::json!({"email": email, "password": password}),
                true,
            )
        };
        let ok = parse("Test@Example.COM", &"a".repeat(8)).ok().unwrap();
        assert_eq!(ok.email, "test@example.com");
        assert!(parse("a@example.com", &"ñ".repeat(128)).is_ok());

        for (email, password, expected) in [
            ("sin-arroba", "contraseña-segura".to_owned(), "email"),
            ("a@b", "contraseña-segura".to_owned(), "email"),
            ("a@example.com", "a".repeat(7), "8 caracteres"),
            ("a@example.com", "a".repeat(129), "128 caracteres"),
            ("a@example.com", " ".repeat(10), "espacios"),
        ] {
            let Err(ApiError::Invalid(detail)) = parse(email, &password) else {
                panic!("debe rechazar {email} / {} caracteres", password.len());
            };
            assert!(detail.contains(expected), "{detail}");
        }
    }
}
