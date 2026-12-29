//! Retirada de una fuente: borra lo que vino de ella si deja de permitir su uso.
//!
//! La entrada conserva título, tipo, año, total y todo el seguimiento. Pierde la portada
//! enlazada, los géneros y la temporada, salvo la portada propia y la temporada corregida a mano.
//!
//! No apaga la fuente: antes hay que dejar de usarla (en IGDB y Simkl, quitando sus credenciales).
//! Si sigue activa, cada ficha que se abra volverá a guardar su obra.

use std::error::Error;

use sqlx::{Connection, Executor, PgConnection};

const SOURCES: [&str; 4] = ["anilist", "igdb", "simkl", "steam"];

pub async fn run(url: &str, source: Option<&str>) -> Result<(), Box<dyn Error>> {
    let source = source
        .filter(|source| SOURCES.contains(source))
        .ok_or("Indica la fuente: anilist, igdb, simkl o steam")?;
    let mut conn = PgConnection::connect(url).await?;
    conn.execute("SET search_path = public").await?;
    let mut tx = conn.begin().await?;
    // Las fichas bloquean la obra antes que las entradas: mismo orden aquí, sin interbloqueos.
    tx.execute("LOCK TABLE works IN EXCLUSIVE MODE").await?;
    // Solo AniList e IGDB escriben en las entradas.
    let entries = sqlx::query(
        "UPDATE entries e SET
            cover_image = CASE WHEN e.cover_image ~ '^https?://([a-z0-9-]+\\.)*(anilist\\.co|igdb\\.com)/'
                THEN NULL ELSE e.cover_image END,
            genres = NULL,
            season = CASE WHEN e.season IS DISTINCT FROM COALESCE(w.data->>'season', e.season)
                THEN e.season END,
            release_status = NULL
         FROM entries self LEFT JOIN works w
            ON w.source = self.external_source AND w.external_id = self.external_id
         WHERE self.id = e.id AND e.external_source = $1",
    )
    .bind(source)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let works = sqlx::query("DELETE FROM works WHERE source = $1")
        .bind(source)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    println!("Fuente {source} retirada: {works} obras borradas y {entries} entradas limpiadas");
    Ok(())
}
