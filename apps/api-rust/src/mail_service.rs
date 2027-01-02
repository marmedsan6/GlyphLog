//! El transporte no registra ni el destinatario ni la respuesta del servidor SMTP.
use crate::{
    account_service::hash_password,
    auth_repository, device_repository,
    error::ApiError,
    mail_repository as repo,
    recovery_service::{self, RecoveryCodeResponse},
    session_repository,
};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart},
    transport::smtp::authentication::Credentials,
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

pub struct Mailer {
    smtp: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    base: String,
}
pub(crate) const DISABLED: ApiError =
    ApiError::Unavailable("El envío de correo no está configurado");

impl Mailer {
    pub fn from_env() -> Result<Option<Arc<Self>>, &'static str> {
        let mut values = Vec::new();
        for name in [
            "SMTP_HOST",
            "SMTP_PORT",
            "SMTP_USERNAME",
            "SMTP_PASSWORD",
            "MAIL_FROM",
            "PUBLIC_WEB_URL",
        ] {
            values.push(match std::env::var(name) {
                Ok(s) => s,
                Err(std::env::VarError::NotPresent) => String::new(),
                Err(_) => return Err(name),
            });
        }
        Self::configure(values.try_into().expect("seis variables SMTP"))
    }

    fn configure(values: [String; 6]) -> Result<Option<Arc<Self>>, &'static str> {
        if values.iter().all(String::is_empty) {
            return Ok(None);
        }
        let [host, port, username, password, from, base] = values;
        if host.is_empty()
            || host.split('.').any(|s| {
                s.is_empty()
                    || s.len() > 63
                    || s.starts_with('-')
                    || s.ends_with('-')
                    || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            || host.len() > 253
        {
            return Err("SMTP_HOST");
        }
        let builder = match port.as_str() {
            "465" => AsyncSmtpTransport::<Tokio1Executor>::relay(&host),
            "587" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host),
            _ => return Err("SMTP_PORT"),
        }
        .map_err(|_| "SMTP_HOST")?;
        if username.trim().is_empty() || username.contains(char::is_whitespace) {
            return Err("SMTP_USERNAME");
        }
        if password.trim().is_empty() || password.contains(char::is_control) {
            return Err("SMTP_PASSWORD");
        }
        let from = Mailbox::new(
            Some("GlyphLog".into()),
            from.parse().map_err(|_| "MAIL_FROM")?,
        );
        let url = reqwest::Url::parse(&base).map_err(|_| "PUBLIC_WEB_URL")?;
        if url.scheme() != "https"
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || base.contains(char::is_whitespace)
        {
            return Err("PUBLIC_WEB_URL");
        }
        let smtp = builder
            .credentials(Credentials::new(username, password))
            .timeout(Some(Duration::from_secs(15)))
            .build();
        Ok(Some(Arc::new(Self {
            smtp,
            from,
            base: url.origin().ascii_serialization(),
        })))
    }

    pub(crate) fn request(self: Arc<Self>, pool: PgPool, email: String) {
        // También se difiere la consulta para que el tiempo del 202 no delate cuentas.
        tokio::spawn(async move {
            if let Ok(Some(user)) = auth_repository::account_by_email(&pool, &email).await
                && user.hashed_password.is_some()
            {
                let _ = self.issue(&pool, user.id, "recover").await;
            }
        });
    }

    pub(crate) async fn issue(
        self: Arc<Self>,
        pool: &PgPool,
        user: Uuid,
        purpose: &'static str,
    ) -> Result<(), ApiError> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| ApiError::Internal)?;
        let token = hex::encode(bytes);
        let hash = Sha256::digest(token.as_bytes());
        let email = repo::reserve(pool, user, purpose, &hash).await?;
        tokio::spawn(async move {
            if self.send(email, purpose, &token).await.is_err() {
                eprintln!("No se pudo enviar el correo de cuenta");
            }
        });
        Ok(())
    }

    async fn send(&self, email: String, purpose: &str, token: &str) -> Result<(), ()> {
        let (path, subject, text, button, footer) = if purpose == "recover" {
            (
                "recover",
                "Cambia tu contraseña de GlyphLog",
                "Alguien ha pedido cambiar la contraseña de tu cuenta. Si has sido tú, pulsa el botón. El enlace vale una hora y una sola vez.",
                "Cambiar contraseña",
                "Si no has sido tú, no hagas nada: tu contraseña sigue igual.",
            )
        } else {
            (
                "confirm-email",
                "Confirma tu correo en GlyphLog",
                "Confírmalo para poder comentar y publicar en la comunidad. El enlace vale 24 horas. El resto de GlyphLog funciona igual sin confirmarlo.",
                "Confirmar correo",
                "Si no has creado una cuenta en GlyphLog, ignora este mensaje.",
            )
        };
        let link = format!("{}/{path}#token={token}", self.base);
        let plain = format!("{text}\n\n{button}: {link}\n\n{footer}");
        let html = format!(
            r#"<p>{text}</p><p><a href="{link}" style="display:inline-block;padding:12px 18px;background:#243348;color:white">{button}</a></p><p>{footer}</p>"#
        );
        let message = Message::builder()
            .from(self.from.clone())
            .to(Mailbox::new(None, email.parse().map_err(|_| ())?))
            .subject(subject)
            .multipart(MultiPart::alternative_plain_html(plain, html))
            .map_err(|_| ())?;
        self.smtp.send(message).await.map_err(|_| ())?;
        Ok(())
    }
}

pub(crate) async fn confirm(pool: &PgPool, token: &str) -> Result<(), ApiError> {
    let hash = Sha256::digest(token.as_bytes());
    let user = repo::owner(pool, "confirm", &hash).await?;
    let mut tx = pool.begin().await?;
    repo::consume(&mut tx, user, "confirm", &hash).await?;
    tx.commit().await?;
    Ok(())
}

/// Devuelve también el correo de la cuenta, para quitarle los frenos del acceso.
pub(crate) async fn recover(
    pool: &PgPool,
    token: &str,
    password: String,
) -> Result<(String, RecoveryCodeResponse), ApiError> {
    let hash = Sha256::digest(token.as_bytes());
    let user = repo::owner(pool, "recover", &hash).await?;
    let password = hash_password(password).await?;
    let (code, code_hash) = recovery_service::new_code()?;
    let mut tx = pool.begin().await?;
    repo::consume(&mut tx, user, "recover", &hash).await?;
    let email = repo::reset(&mut tx, user, &password, &code_hash).await?;
    session_repository::revoke_all(&mut tx, user, None).await?;
    device_repository::revoke_all(&mut tx, user).await?;
    tx.commit().await?;
    let response = RecoveryCodeResponse {
        recovery_code: code,
    };
    Ok((email, response))
}

#[cfg(test)]
impl Mailer {
    pub(crate) fn fake(port: u16) -> Arc<Self> {
        Arc::new(Self {
            smtp: AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous("127.0.0.1")
                .port(port)
                .build(),
            from: "GlyphLog <test@example.com>".parse().unwrap(),
            base: "https://example.com".into(),
        })
    }
}

#[test]
fn valida_configuracion_smtp_sin_conectar() {
    assert!(matches!(Mailer::configure(Default::default()), Ok(None)));
    let config = [
        "smtp.gmail.com",
        "465",
        "test@example.com",
        "fixture",
        "test@example.com",
        "https://example.com",
    ]
    .map(str::to_owned);
    assert!(matches!(Mailer::configure(config.clone()), Ok(Some(_))));
    for (i, key) in [
        "SMTP_HOST",
        "SMTP_PORT",
        "SMTP_USERNAME",
        "SMTP_PASSWORD",
        "MAIL_FROM",
        "PUBLIC_WEB_URL",
    ]
    .iter()
    .enumerate()
    {
        let mut bad = config.clone();
        bad[i].clear();
        assert_eq!(Mailer::configure(bad).err(), Some(*key));
    }
    let mut bad = config;
    bad[1] = "587".into();
    bad[5] = "http://example.com".into();
    assert_eq!(Mailer::configure(bad).err(), Some("PUBLIC_WEB_URL"));
}
