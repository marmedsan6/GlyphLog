//! Arranque del servidor con configuración del entorno.

#![forbid(unsafe_code)]

mod migrations;
mod purge;

use std::{
    env,
    error::Error,
    io,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};

use axum::http::HeaderValue;
use glyphlog_api_rust::{AccountConfig, router_with_account_config, with_proxy_headers};
use jsonwebtoken::Algorithm;
use sqlx::postgres::PgPoolOptions;
use tokio::net::{TcpListener, TcpSocket};

/// Conexiones que esperan a que la API las acepte. Con las 1.024 por defecto, una ráfaga
/// llenaba la cola mientras el único hilo estaba ocupado y nginx respondía 502.
const LISTEN_BACKLOG: u32 = 4096;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let address = env::var("GLYPHLOG_RUST_BIND").unwrap_or_else(|_| "127.0.0.1:8001".into());
    let command = env::args().nth(1);
    if command.as_deref() == Some("--openapi") {
        print!("{}", glyphlog_api_rust::openapi_json()?);
        return Ok(());
    }
    if command.as_deref() == Some("--healthcheck") {
        return healthcheck(&address).await;
    }

    let database_url = env::var("DATABASE_URL")?;
    let database_url = database_url
        .strip_prefix("postgresql+asyncpg://")
        .map_or_else(|| database_url.clone(), |url| format!("postgresql://{url}"));
    match command.as_deref() {
        Some("--migrate") => return migrations::run(&database_url, migrations::Command::Up).await,
        Some("--migrate-revert") => {
            return migrations::run(&database_url, migrations::Command::Revert).await;
        }
        Some("--purge-source") => {
            return purge::run(&database_url, env::args().nth(2).as_deref()).await;
        }
        _ => {}
    }
    let secret = env::var("SECRET_KEY")?;
    if secret.chars().count() < 32 {
        return Err(config_error("SECRET_KEY debe tener al menos 32 caracteres").into());
    }
    let algorithm = match env::var("ALGORITHM").as_deref().unwrap_or("HS256") {
        "HS256" => Algorithm::HS256,
        "HS384" => Algorithm::HS384,
        "HS512" => Algorithm::HS512,
        _ => return Err(config_error("ALGORITHM debe ser HS256, HS384 o HS512").into()),
    };
    let origins = allowed_origins()?;
    let defaults = AccountConfig::default();
    let turnstile_secret = env::var("TURNSTILE_SECRET_KEY").unwrap_or_default();
    if turnstile_secret.is_empty() {
        eprintln!(
            "Aviso: TURNSTILE_SECRET_KEY sin configurar. Registro, acceso y recuperación sin captcha."
        );
    }
    let account = AccountConfig {
        mailer: glyphlog_api_rust::Mailer::from_env().map_err(|name| {
            config_error(&format!("Configuración incorrecta o incompleta en {name}"))
        })?,
        turnstile_secret,
        turnstile_hostname: turnstile_hostname(
            env::var("TURNSTILE_HOSTNAME").ok(),
            defaults.turnstile_hostname,
        ),
        turnstile_url: defaults.turnstile_url,
        access_token_expire_minutes: env::var("ACCESS_TOKEN_EXPIRE_MINUTES")
            .map_or(Ok(defaults.access_token_expire_minutes), |value| {
                value.trim().parse()
            })?,
        rate_limit_register: env::var("RATE_LIMIT_REGISTER")
            .unwrap_or(defaults.rate_limit_register),
        rate_limit_login: env::var("RATE_LIMIT_LOGIN").unwrap_or(defaults.rate_limit_login),
        rate_limit_login_account: env::var("RATE_LIMIT_LOGIN_ACCOUNT")
            .unwrap_or(defaults.rate_limit_login_account),
        google_client_id: env::var("GOOGLE_CLIENT_ID").unwrap_or_default(),
        google_jwks_url: env::var("GOOGLE_JWKS_URL").unwrap_or(defaults.google_jwks_url),
        // En producción la cookie va con `Secure`; en desarrollo sobre http, no.
        refresh_cookie_secure: match env::var("REFRESH_COOKIE_SECURE").as_deref() {
            Ok("false") => false,
            Ok("true") | Err(_) => defaults.refresh_cookie_secure,
            Ok(_) => {
                return Err(config_error("REFRESH_COOKIE_SECURE debe ser true o false").into());
            }
        },
        refresh_ttl_days: env::var("REFRESH_TTL_DAYS")
            .map_or(Ok(defaults.refresh_ttl_days), |value| value.trim().parse())?,
        refresh_reuse_grace_seconds: env::var("REFRESH_REUSE_GRACE_SECONDS")
            .map_or(Ok(defaults.refresh_reuse_grace_seconds), |value| {
                value.trim().parse()
            })?,
        // Vacía o sin poner, nadie ve el buzón. Mal escrita, se avisa al arrancar.
        admin_user_id: match env::var("GLYPHLOG_ADMIN_USER_ID") {
            Ok(id) if !id.trim().is_empty() => Some(id.trim().parse().map_err(|_| {
                config_error("GLYPHLOG_ADMIN_USER_ID debe ser el identificador de una cuenta")
            })?),
            _ => None,
        },
    };
    let mut pool_options = PgPoolOptions::new().max_connections(15);
    if let Ok(zone) = env::var("PGTZ") {
        // SQLx inicia la sesión en UTC. Las agrupaciones de estadísticas necesitan
        // la misma zona de sesión que usa FastAPI en el despliegue.
        pool_options = pool_options.after_connect(move |conn, _| {
            let zone = zone.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('TimeZone', $1, false)")
                    .bind(zone)
                    .execute(conn)
                    .await?;
                Ok(())
            })
        });
    }
    let pool = pool_options.connect(&database_url).await?;
    let listener = listen(&address).await?;
    eprintln!("GlyphLog Rust escucha en {}", listener.local_addr()?);
    tokio::spawn(glyphlog_api_rust::run_simkl(pool.clone()));
    tokio::spawn(glyphlog_api_rust::run_session_cleanup(pool.clone()));
    let app = router_with_account_config(pool, &secret, algorithm, origins, account);
    let app = with_proxy_headers(app, &env::var("FORWARDED_ALLOW_IPS").unwrap_or_default());
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn listen(address: &str) -> io::Result<TcpListener> {
    let mut failure = io::Error::new(io::ErrorKind::InvalidInput, "dirección sin resolver");
    for candidate in tokio::net::lookup_host(address).await? {
        match bind(candidate) {
            Ok(listener) => return Ok(listener),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

fn bind(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = if address.is_ipv4() {
        TcpSocket::new_v4()?
    } else {
        TcpSocket::new_v6()?
    };
    // Como `TcpListener::bind`: deja arrancar aunque queden conexiones cerrándose.
    socket.set_reuseaddr(true)?;
    socket.bind(address)?;
    socket.listen(LISTEN_BACKLOG)
}

async fn healthcheck(address: &str) -> Result<(), Box<dyn Error>> {
    let address = match address.parse::<SocketAddr>() {
        Ok(SocketAddr::V4(addr)) if addr.ip().is_unspecified() => {
            SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port())).to_string()
        }
        Ok(SocketAddr::V6(addr)) if addr.ip().is_unspecified() => {
            SocketAddr::from((Ipv6Addr::LOCALHOST, addr.port())).to_string()
        }
        _ => address.to_owned(),
    };
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()?
        .get(format!("http://{address}/health"))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

fn allowed_origins() -> Result<Vec<HeaderValue>, Box<dyn Error>> {
    let origins =
        env::var("ALLOWED_ORIGINS").unwrap_or_else(|_| r#"["http://localhost:5173"]"#.into());
    let origins = serde_json::from_str::<Vec<String>>(&origins)?;
    if origins.iter().any(|origin| origin == "*") {
        return Err(config_error("ALLOWED_ORIGINS debe enumerar los orígenes permitidos").into());
    }
    origins
        .iter()
        .map(|origin| HeaderValue::from_str(origin).map_err(Into::into))
        .collect()
}

fn config_error(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn turnstile_hostname(value: Option<String>, default: String) -> String {
    value
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
}

#[test]
fn turnstile_usa_el_host_por_defecto_si_falta_o_esta_vacio() {
    let default = AccountConfig::default().turnstile_hostname;
    for value in [None, Some(String::new()), Some("   ".into())] {
        assert_eq!(
            turnstile_hostname(value, default.clone()),
            "glyphlog.qzz.io"
        );
    }
    assert_eq!(
        turnstile_hostname(Some(" otro.example ".into()), default),
        "otro.example"
    );
}
