//! Arranque del piloto con configuración local o de entorno de pruebas.

#![forbid(unsafe_code)]

use std::{env, error::Error, io};

use axum::http::HeaderValue;
use glyphlog_api_rust::router;
use jsonwebtoken::Algorithm;
use sqlx::postgres::PgPoolOptions;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let database_url = env::var("DATABASE_URL")?;
    let database_url = database_url
        .strip_prefix("postgresql+asyncpg://")
        .map_or_else(|| database_url.clone(), |url| format!("postgresql://{url}"));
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
    let pool = PgPoolOptions::new()
        .max_connections(15)
        .connect(&database_url)
        .await?;
    let address = env::var("GLYPHLOG_RUST_BIND").unwrap_or_else(|_| "127.0.0.1:8001".into());
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!("GlyphLog Rust escucha en {}", listener.local_addr()?);
    axum::serve(listener, router(pool, &secret, algorithm, origins)).await?;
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
