//! Migración explícita de bases nuevas y adopción del último esquema de Alembic.

use std::{collections::BTreeSet, error::Error};

use sqlx::{
    Connection, Executor, PgConnection,
    migrate::{Migrate, Migration, Migrator},
};

const ALEMBIC_HEAD: &str = "f8c4e6a1b3d5";
const BASELINE: i64 = 1;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub enum Command {
    Up,
    Revert,
}

pub async fn run(url: &str, command: Command) -> Result<()> {
    let mut conn = PgConnection::connect(url).await?;
    conn.execute("SET search_path = public").await?;
    // El mismo bloqueo de SQLx cubre la inspección, la adopción y la subida o
    // bajada. La conexión es exclusiva del comando y al cerrarla se libera.
    conn.lock().await?;
    let mut migrator = sqlx::migrate!();
    migrator.set_locking(false);

    let tracked: bool =
        sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NOT NULL")
            .fetch_one(&mut conn)
            .await?;
    let applied = if tracked {
        conn.list_applied_migrations().await?
    } else {
        Vec::new()
    };

    match command {
        Command::Up => {
            if applied.is_empty() {
                let baseline = migrator
                    .iter()
                    .find(|m| m.version == BASELINE && m.migration_type.is_up_migration())
                    .ok_or("Falta la migración inicial de GlyphLog")?;
                adopt_if_needed(&mut conn, baseline).await?;
            } else if !applied.iter().any(|m| m.version == BASELINE) {
                return Err("Historial de SQLx incoherente: falta la foto inicial".into());
            }
            migrator.run(&mut conn).await?;
        }
        Command::Revert => {
            let last = applied
                .last()
                .ok_or("No hay migraciones de SQLx que revertir")?;
            revert(&mut conn, &migrator, last.version).await?;
        }
    }
    conn.close().await?;
    Ok(())
}

async fn revert(conn: &mut PgConnection, migrator: &Migrator, last: i64) -> Result<()> {
    if last <= BASELINE {
        return Err("No se puede revertir la foto inicial: se borrarían todos los datos".into());
    }
    if !migrator
        .iter()
        .any(|m| m.version == last && m.migration_type.is_down_migration())
    {
        return Err(format!("Falta la bajada de la migración {last}").into());
    }
    // undo revierte todas las versiones estrictamente superiores al objetivo.
    migrator.undo(conn, last - 1).await?;
    Ok(())
}

async fn adopt_if_needed(conn: &mut PgConnection, baseline: &Migration) -> Result<()> {
    let mut tx = conn.begin().await?;
    let alembic: bool =
        sqlx::query_scalar("SELECT to_regclass('public.alembic_version') IS NOT NULL")
            .fetch_one(&mut *tx)
            .await?;
    if !alembic {
        let table: Option<String> = sqlx::query_scalar(
            "SELECT tablename FROM pg_tables WHERE schemaname = 'public'
             AND tablename <> '_sqlx_migrations' LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(name) = table {
            return Err(format!(
                "Existe la tabla {name} sin alembic_version ni foto inicial de SQLx"
            )
            .into());
        }
        tx.commit().await?;
        return Ok(());
    }

    let versions: Vec<String> =
        sqlx::query_scalar("SELECT version_num FROM public.alembic_version")
            .fetch_all(&mut *tx)
            .await?;
    if versions != [ALEMBIC_HEAD] {
        return Err(format!(
            "Se esperaba solo la versión de Alembic {ALEMBIC_HEAD}, se encontró {versions:?}"
        )
        .into());
    }
    validate_schema(&mut tx).await?;

    // SQLx 0.8 no ofrece una operación para registrar una migración sin ejecutarla.
    // La tabla y el registro se confirman juntos, solo tras validar todo el esquema.
    tx.ensure_migrations_table().await?;
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES ($1, $2, true, $3, 0)",
    )
    .bind(baseline.version)
    .bind(baseline.description.as_ref())
    .bind(baseline.checksum.as_ref())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn validate_schema(conn: &mut PgConnection) -> Result<()> {
    // La referencia sale de la propia foto en una BD vacía. Así la adopción
    // solo lee catálogos y no necesita permisos para crear esquemas temporales.
    let rows: Vec<String> = sqlx::query_scalar(include_str!("migrations/catalog.sql"))
        .fetch_all(conn)
        .await?;
    let actual: BTreeSet<_> = rows.iter().map(String::as_str).collect();
    let expected: BTreeSet<_> = include_str!("migrations/baseline.txt").lines().collect();
    if let Some(missing) = expected.difference(&actual).next() {
        return Err(format!("Esquema incompatible. Falta o difiere: {missing}").into());
    }
    if let Some(extra) = actual.difference(&expected).next() {
        return Err(format!("Esquema incompatible. Sobra: {extra}").into());
    }
    Ok(())
}
