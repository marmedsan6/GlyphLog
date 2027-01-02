//! Pruebas del binario sin SECRET_KEY. La URL de mantenimiento solo se usa
//! para crear y eliminar una base desechable por prueba.

use std::{
    env,
    panic::{AssertUnwindSafe, resume_unwind},
    process::{Command, Output, Stdio},
};

use futures_util::FutureExt;
use reqwest::Url;
use sqlx::{Connection, Executor, PgConnection, migrate::Migrate};
use uuid::Uuid;

const BASELINE: &str = include_str!("../migrations/0001_baseline.up.sql");
const HEAD: &str = "f8c4e6a1b3d5";

async fn with_database(test: impl AsyncFnOnce(&mut PgConnection, &str)) {
    let mut url = Url::parse(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap()).unwrap();
    let mut admin = PgConnection::connect(url.as_str()).await.unwrap();
    let name = format!("glyphlog_mig_{}", Uuid::new_v4().simple());
    url.set_path(&name);
    admin
        .execute(format!("CREATE DATABASE {name}").as_str())
        .await
        .unwrap();
    let result = AssertUnwindSafe(async {
        let mut db = PgConnection::connect(url.as_str()).await.unwrap();
        let current: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&mut db)
            .await
            .unwrap();
        assert_eq!(current, name);
        test(&mut db, url.as_str()).await;
    })
    .catch_unwind()
    .await;
    admin
        .execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str())
        .await
        .unwrap();
    if let Err(panic) = result {
        resume_unwind(panic);
    }
}

fn command(url: &str, action: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_glyphlog-api-rust"));
    command
        .env_remove("SECRET_KEY")
        .env("DATABASE_URL", url)
        .arg(action)
        .stderr(Stdio::piped());
    command
}

fn success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn rejected(url: &str, action: &str, reason: &str) {
    let output = command(url, action).output().unwrap();
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && message.contains(reason),
        "{message}"
    );
}

/// Baja migraciones hasta dejar `version` como la última: así añadir una no cambia estas pruebas.
async fn revert_to(db: &mut PgConnection, url: &str, version: i64) {
    let last = "SELECT max(version) FROM _sqlx_migrations WHERE success";
    while sqlx::query_scalar::<_, i64>(last)
        .fetch_one(&mut *db)
        .await
        .unwrap()
        > version
    {
        success(command(url, "--migrate-revert").output().unwrap());
    }
}

async fn legacy(db: &mut PgConnection) {
    db.execute(BASELINE).await.unwrap();
    db.execute("CREATE TABLE alembic_version (version_num varchar(32) PRIMARY KEY)")
        .await
        .unwrap();
    sqlx::query("INSERT INTO alembic_version VALUES ($1)")
        .bind(HEAD)
        .execute(db)
        .await
        .unwrap();
}

async fn no_history(db: &mut PgConnection) {
    let absent: bool = sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NULL")
        .fetch_one(db)
        .await
        .unwrap();
    assert!(absent);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn empty_database_gets_the_embedded_schema() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        let absent: bool =
            sqlx::query_scalar("SELECT to_regclass('public.alembic_version') IS NULL")
                .fetch_one(&mut *db)
                .await
                .unwrap();
        assert!(absent);
        let applied: bool =
            sqlx::query_scalar("SELECT success FROM _sqlx_migrations WHERE version = 1")
                .fetch_one(db)
                .await
                .unwrap();
        assert!(applied);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn catalog_reference_is_generated_from_baseline_alone() {
    with_database(async |db, _| {
        db.execute("SET search_path = public").await.unwrap();
        db.execute(BASELINE).await.unwrap();
        let lines: Vec<String> = sqlx::query_scalar(include_str!("../src/migrations/catalog.sql"))
            .fetch_all(db)
            .await
            .unwrap();
        assert_eq!(
            lines.join("\n"),
            include_str!("../src/migrations/baseline.txt").trim_end()
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn adoption_preserves_rows_and_alembic_revision() {
    with_database(async |db, url| {
        legacy(db).await;
        db.execute(
            "INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'test@example.invalid')",
        )
        .await
        .unwrap();
        // Las columnas que añaden la 0006, la 0011, la 0014 y la 0015 no cuentan: lo que se comprueba es lo que ya había.
        let row = "SELECT (to_jsonb(u) - 'recovery_code_hash' - 'hidden_types' - 'email_verified' - 'activity_visibility' - 'suspended_at')::text, xmin::text FROM users u";
        let before: (String, String) = sqlx::query_as(row).fetch_one(&mut *db).await.unwrap();
        success(command(url, "--migrate").output().unwrap());
        let after: (String, String) = sqlx::query_as(row).fetch_one(&mut *db).await.unwrap();
        assert_eq!(before, after);
        let (revision, time): (String, i64) = sqlx::query_as(
            "SELECT version_num, execution_time FROM alembic_version
             CROSS JOIN _sqlx_migrations WHERE version = 1",
        )
        .fetch_one(db)
        .await
        .unwrap();
        assert_eq!(revision, HEAD);
        assert_eq!(time, 0);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn requires_exactly_one_matching_revision() {
    with_database(async |db, url| {
        legacy(db).await;
        for change in [
            "UPDATE alembic_version SET version_num = 'anterior'",
            "INSERT INTO alembic_version VALUES ('f8c4e6a1b3d5')",
            "DELETE FROM alembic_version",
        ] {
            db.execute(change).await.unwrap();
            rejected(url, "--migrate", HEAD);
            no_history(db).await;
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn rejects_drift_before_writing_history() {
    with_database(async |db, url| {
        legacy(db).await;
        for (change, reason, restore) in [
            (
                "ALTER TABLE users ALTER COLUMN bio TYPE text",
                "users.bio",
                "ALTER TABLE users ALTER COLUMN bio TYPE varchar(500)",
            ),
            (
                "ALTER TABLE users ALTER COLUMN bio SET NOT NULL",
                "users.bio",
                "ALTER TABLE users ALTER COLUMN bio DROP NOT NULL",
            ),
            (
                "DROP INDEX ix_entries_user_id",
                "ix_entries_user_id",
                "CREATE INDEX ix_entries_user_id ON entries(user_id)",
            ),
            (
                "ALTER TABLE entries RENAME CONSTRAINT ck_entries_season_valid TO changed",
                "ck_entries_season_valid",
                "ALTER TABLE entries RENAME CONSTRAINT changed TO ck_entries_season_valid",
            ),
        ] {
            db.execute(change).await.unwrap();
            rejected(url, "--migrate", reason);
            no_history(db).await;
            db.execute(restore).await.unwrap();
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn rejects_untracked_tables() {
    with_database(async |db, url| {
        db.execute("CREATE TABLE users (id uuid)").await.unwrap();
        rejected(url, "--migrate", "users");
        no_history(db).await;
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn repeated_adoption_does_not_rewrite_history() {
    with_database(async |db, url| {
        legacy(db).await;
        let history = "SELECT xmin::text, checksum FROM _sqlx_migrations WHERE version = 1";
        success(command(url, "--migrate").output().unwrap());
        let before: (String, Vec<u8>) = sqlx::query_as(history).fetch_one(&mut *db).await.unwrap();
        success(command(url, "--migrate").output().unwrap());
        let after: (String, Vec<u8>) = sqlx::query_as(history).fetch_one(db).await.unwrap();
        assert_eq!(before, after);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn concurrent_adoptions_share_the_sqlx_lock() {
    with_database(async |db, url| {
        legacy(db).await;
        let first = command(url, "--migrate").spawn().unwrap();
        let second = command(url, "--migrate").spawn().unwrap();
        success(first.wait_with_output().unwrap());
        success(second.wait_with_output().unwrap());
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE version = 1")
                .fetch_one(db)
                .await
                .unwrap();
        assert_eq!(count, 1);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn refuses_to_revert_the_baseline() {
    with_database(async |db, url| {
        // Mantener esta prueba en la versión 1 cuando se añadan más migraciones.
        let migrator = sqlx::migrate!();
        let baseline = migrator
            .iter()
            .find(|m| m.version == 1 && m.migration_type.is_up_migration())
            .unwrap();
        db.ensure_migrations_table().await.unwrap();
        db.apply(baseline).await.unwrap();
        rejected(url, "--migrate-revert", "foto inicial");
        let applied: bool =
            sqlx::query_scalar("SELECT success FROM _sqlx_migrations WHERE version = 1")
                .fetch_one(db)
                .await
                .unwrap();
        assert!(applied);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn adopted_baseline_upgrades_and_reverts_without_truncating_hours() {
    with_database(async |db, url| {
        legacy(db).await;
        success(command(url, "--migrate").output().unwrap());
        let versions = "SELECT version FROM _sqlx_migrations WHERE success ORDER BY version";
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16]);
        // Sin series ni películas, las cuatro de la etapa 5 se bajan sin condiciones.
        revert_to(db, url, 6).await;
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1,2,3,4,5,6]);
        success(command(url, "--migrate-revert").output().unwrap());
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1,2,3,4,5]);
        // La 0005 solo añade la tabla de sesiones: se baja sin condiciones.
        success(command(url, "--migrate-revert").output().unwrap());
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1,2,3,4]);
        success(command(url, "--migrate-revert").output().unwrap());
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1,2,3]);
        // La 0003 solo guarda caché: se baja sin condiciones y deja la 0002 al descubierto.
        success(command(url, "--migrate-revert").output().unwrap());
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1,2]);
        db.execute("INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'game@example.invalid');
            INSERT INTO entries (id, user_id, title, type, status, progress_total, current_progress)
            SELECT gen_random_uuid(), id, 'Hades', 'game', 'watching', 10, 12.5 FROM users").await.unwrap();
        for change in [
            "UPDATE entries SET type = 'anime'",
            "UPDATE entries SET type = 'manga'",
            "UPDATE entries SET release_status = 'finished'",
        ] {
            assert!(db.execute(change).await.is_err());
        }
        rejected(url, "--migrate-revert", "juegos con más horas");
        assert!(sqlx::query_scalar::<_, bool>("SELECT release_status IS NULL AND current_progress = 12.5 AND progress_total = 10 FROM entries").fetch_one(&mut *db).await.unwrap());
        db.execute("UPDATE entries SET progress_total = NULL").await.unwrap();
        success(command(url, "--migrate-revert").output().unwrap());
        assert_eq!(sqlx::query_scalar::<_, i64>(versions).fetch_all(&mut *db).await.unwrap(), [1]);
        assert!(db.execute("UPDATE entries SET progress_total = 10").await.is_err());
        success(command(url, "--migrate").output().unwrap());
        db.execute("UPDATE entries SET type = 'anime', release_status = 'ongoing'").await.unwrap();
        assert!(db.execute("UPDATE entries SET release_status = 'other'").await.is_err());
    }).await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn purging_a_source_keeps_the_tracking_and_what_the_person_wrote() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        db.execute(
            "INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'purge@example.invalid');
            INSERT INTO entries (id, user_id, title, type, status, cover_image, genres, season, year,
                progress_total, current_progress, release_status, external_source, external_id)
            SELECT gen_random_uuid(), u.id, v.title, v.type::entry_type, 'watching', v.cover,
                '[\"Drama\"]', v.season, 2023, 28, 17, v.release, v.source, v.external_id
            FROM users u, (VALUES
                ('Frieren', 'anime', 'https://s4.anilist.co/f.jpg', 'fall', 'ongoing', 'anilist', '1'),
                ('Corregida', 'anime', '/uploads/covers/a.png', 'spring', 'ongoing', 'anilist', '2'),
                ('Hades', 'game', 'https://images.igdb.com/h.jpg', NULL, NULL, 'igdb', '1'),
                ('Serie', 'series', '/api/v1/external/images/shows/1/ab/poster.webp', NULL, 'ongoing', 'trakt', '1')
            ) AS v(title, type, cover, season, release, source, external_id);
            INSERT INTO works (source, external_id, data) VALUES
                ('anilist', '1', '{\"season\": \"fall\"}'), ('anilist', '2', '{\"season\": \"fall\"}'), ('simkl', '1', '{}'), ('igdb', '1', '{}'),
                ('trakt_show', '1', '{}'), ('trakt_film', '1', '{}'), ('simkl_show', '1', '{}')",
        )
        .await
        .unwrap();
        let purge = |source: &str| {
            let mut purge = command(url, "--purge-source");
            purge.arg(source);
            purge
        };
        assert!(!purge("otra").output().unwrap().status.success());
        success(purge("anilist").output().unwrap());
        success(purge("trakt").output().unwrap());

        type Row = (String, Option<String>, Option<String>, bool, bool);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT title, cover_image, season, genres IS NULL,
                year = 2023 AND progress_total = 28 AND current_progress = 17
             FROM entries ORDER BY title",
        )
        .fetch_all(&mut *db)
        .await
        .unwrap();
        let row = |title: &str, cover: Option<&str>, season: Option<&str>, no_genres| {
            (title.to_owned(), cover.map(str::to_owned), season.map(str::to_owned), no_genres, true)
        };
        assert_eq!(
            rows,
            [
                row("Corregida", Some("/uploads/covers/a.png"), Some("spring"), true),
                row("Frieren", None, None, true),
                row("Hades", Some("https://images.igdb.com/h.jpg"), None, false),
                row("Serie", None, None, true),
            ]
        );
        let left: Vec<String> = sqlx::query_scalar("SELECT source::text FROM works ORDER BY 1")
            .fetch_all(&mut *db)
            .await
            .unwrap();
        assert_eq!(left, ["igdb", "simkl", "simkl_show"]);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn repeated_works_stop_the_upgrade_and_stored_series_stop_the_revert() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        revert_to(db, url, 8).await;
        db.execute(
            "INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'dup@example.invalid');
            INSERT INTO entries (id, user_id, title, type, status, external_source, external_id)
            SELECT gen_random_uuid(), id, title, 'anime', 'watching', 'anilist', '1'
            FROM users, (VALUES ('Frieren'), ('Sousou no Frieren')) AS v(title)",
        )
        .await
        .unwrap();
        // La persona decide cuál se queda: la migración para y las nombra.
        rejected(url, "--migrate", "Sousou no Frieren");
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM entries")
            .fetch_one(&mut *db)
            .await
            .unwrap();
        assert_eq!(left, 2);

        db.execute("DELETE FROM entries WHERE title = 'Frieren'")
            .await
            .unwrap();
        success(command(url, "--migrate").output().unwrap());
        db.execute(
            "INSERT INTO entries (id, user_id, title, type, status)
            SELECT gen_random_uuid(), id, 'Breaking Bad', 'series', 'watching' FROM users",
        )
        .await
        .unwrap();
        revert_to(db, url, 7).await;
        rejected(url, "--migrate-revert", "Hay series o películas guardadas");
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM entries WHERE type = 'series'")
            .fetch_one(db)
            .await
            .unwrap();
        assert_eq!(kept, 1);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn sending_series_to_simkl_starts_from_what_is_already_there() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        revert_to(db, url, 9).await;
        db.execute(
            "INSERT INTO users (id, email) VALUES
                (gen_random_uuid(), 'sends@example.invalid'), (gen_random_uuid(), 'reads@example.invalid');
            INSERT INTO simkl_connections (user_id, grant_id, tokens, expires_at, can_write, send_changes, activities)
            SELECT id, gen_random_uuid(), '', now(), true, email LIKE 'sends%', '{\"all\": \"a\"}' FROM users;
            INSERT INTO entries (id, user_id, title, type, status, current_progress, external_source, external_id)
            SELECT gen_random_uuid(), u.id, v.title, v.type::entry_type, 'completed', v.seen, v.source, v.id
            FROM users u, (VALUES
                ('Serie', 'series', 5, 'trakt', '1'), ('Película', 'movie', 1, 'trakt', '1'),
                ('A mano', 'series', 5, NULL, NULL), ('Anime', 'anime', 5, 'anilist', '1')
            ) AS v(title, type, seen, source, id)",
        )
        .await
        .unwrap();
        success(command(url, "--migrate").output().unwrap());
        let synced = "SELECT u.email || ' ' || e.title || ' ' || s.progress FROM simkl_synced_entries s
            JOIN entries e ON e.id = s.entry_id JOIN users u ON u.id = s.user_id ORDER BY 1";
        let rows: Vec<String> = sqlx::query_scalar(synced).fetch_all(&mut *db).await.unwrap();
        // El anime sin marcar es un cambio pendiente de verdad: sigue así.
        assert_eq!(rows, ["sends@example.invalid Película 1", "sends@example.invalid Serie 5"]);

        db.execute("UPDATE simkl_connections SET activities = '{\"all\": \"a\", \"lists\": [\"shows\"]}'")
            .await
            .unwrap();
        revert_to(db, url, 9).await;
        let rows: Vec<String> = sqlx::query_scalar(synced).fetch_all(&mut *db).await.unwrap();
        assert!(rows.is_empty());
        let lists: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM simkl_connections WHERE activities <> '{\"all\": \"a\"}'::jsonb",
        )
        .fetch_one(&mut *db)
        .await
        .unwrap();
        assert_eq!(lists, 0);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn lists_reach_the_accounts_that_already_exist_and_revert_without_losing_works() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        revert_to(db, url, 11).await;
        db.execute(
            "INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'before@example.invalid');
            INSERT INTO entries (id, user_id, title, type, status)
            SELECT gen_random_uuid(), id, 'Hades', 'game', 'watching' FROM users",
        )
        .await
        .unwrap();
        let work = "SELECT (to_jsonb(e) - 'favorited_at')::text FROM entries e";
        let before: String = sqlx::query_scalar(work).fetch_one(&mut *db).await.unwrap();

        success(command(url, "--migrate").output().unwrap());
        db.execute(
            "UPDATE entries SET favorited_at = now();
            INSERT INTO lists (id, user_id, name, kind)
            SELECT gen_random_uuid(), id, 'Una', 'manual' FROM users;
            INSERT INTO list_entries (list_id, entry_id)
            SELECT l.id, e.id FROM lists l, entries e",
        )
        .await
        .unwrap();
        // Una lista que llena la persona no puede llevar filtros.
        assert!(
            db.execute("UPDATE lists SET filter_min_rating = 9")
                .await
                .is_err()
        );

        revert_to(db, url, 11).await;
        let after: String = sqlx::query_scalar(work).fetch_one(&mut *db).await.unwrap();
        assert_eq!(before, after);
        success(command(url, "--migrate").output().unwrap());
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn google_link_preserves_existing_credentials_in_both_directions() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        revert_to(db, url, 12).await;
        db.execute(
            "INSERT INTO users (id, email, provider, provider_id, hashed_password, recovery_code_hash)
             VALUES (gen_random_uuid(), 'local@example.com', 'local', NULL, 'hash', decode(repeat('00',32),'hex')),
                    (gen_random_uuid(), 'google@example.com', 'google', 'original', NULL, NULL)",
        )
        .await
        .unwrap();
        let credentials = "SELECT email, provider, provider_id, hashed_password, recovery_code_hash
                           FROM users ORDER BY email";
        type Row = (String, String, Option<String>, Option<String>, Option<Vec<u8>>);
        let before = sqlx::query_as::<_, Row>(credentials).fetch_all(&mut *db).await.unwrap();
        success(command(url, "--migrate").output().unwrap());
        assert_eq!(sqlx::query_as::<_, Row>(credentials).fetch_all(&mut *db).await.unwrap(), before);
        assert!(db.execute("UPDATE users SET provider_id = 'original' WHERE provider = 'local'").await.is_err());
        db.execute("UPDATE users SET provider_id = 'nuevo' WHERE provider = 'local'").await.unwrap();
        revert_to(db, url, 12).await;
        assert_eq!(sqlx::query_as::<_, Row>(credentials).fetch_all(db).await.unwrap(), before);
    })
    .await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn mail_migration_verifies_only_google_and_cascades() {
    with_database(async |db,url|{
        success(command(url,"--migrate").output().unwrap());
        revert_to(db,url,13).await;
        db.execute("INSERT INTO users(id,email,provider,provider_id) VALUES
          (gen_random_uuid(),'a@example.com','local',NULL),
          (gen_random_uuid(),'b@example.com','local','linked'),
          (gen_random_uuid(),'c@example.com','google','original')").await.unwrap();
        success(command(url,"--migrate").output().unwrap());
        assert_eq!(sqlx::query_scalar::<_,bool>("SELECT email_verified FROM users ORDER BY email").fetch_all(&mut *db).await.unwrap(),[false,true,true]);
        db.execute("INSERT INTO account_mail_tokens SELECT id,'confirm',decode(repeat('00',32),'hex'),now() FROM users WHERE NOT email_verified;
        DELETE FROM users WHERE NOT email_verified").await.unwrap();
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM account_mail_tokens").fetch_one(&mut *db).await.unwrap(),0);
        revert_to(db,url,13).await;
        assert!(sqlx::query_scalar::<_,bool>("SELECT to_regclass('account_mail_tokens') IS NULL AND to_regclass('account_mail_sends') IS NULL").fetch_one(db).await.unwrap());
    }).await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn community_keeps_existing_accounts_and_works_on_upgrade_and_revert() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        revert_to(db, url, 14).await;
        db.execute(
            "INSERT INTO users (id, email, username) VALUES
                (gen_random_uuid(), 'a@example.com', 'ana'),
                (gen_random_uuid(), 'b@example.com', 'bea');
             INSERT INTO entries (id, user_id, title, type, status, external_source, external_id)
             SELECT gen_random_uuid(), id, 'Serie', 'anime', 'completed', 'anilist', '12'
             FROM users WHERE username = 'ana'",
        ).await.unwrap();
        success(command(url, "--migrate").output().unwrap());
        let defaults: bool = sqlx::query_scalar(
            "SELECT bool_and(activity_visibility = 'friends' AND suspended_at IS NULL) FROM users",
        ).fetch_one(&mut *db).await.unwrap();
        assert!(defaults);

        db.execute(
            "INSERT INTO comments (user_id, entry_id, type, external_source, external_id,
                recommended, text)
             SELECT user_id, id, type, external_source, external_id, true, 'Mi comentario'
             FROM entries;
             INSERT INTO friendships (requester_id, addressee_id)
             SELECT a.id, b.id FROM users a, users b WHERE a.username = 'ana' AND b.username = 'bea';
             INSERT INTO blocks (blocker_id, blocked_id)
             SELECT requester_id, addressee_id FROM friendships;
             INSERT INTO comment_reports (target_id, reporter_id, author_id, text, entry_title,
                type, external_source, external_id, reason)
             SELECT c.id, u.id, c.user_id, c.text, 'Serie', c.type, c.external_source,
                c.external_id, 'other'
             FROM comments c, users u WHERE u.username = 'bea'",
        ).await.unwrap();
        for invalid in [
            "INSERT INTO friendships (requester_id, addressee_id)
             SELECT addressee_id, requester_id FROM friendships",
            "INSERT INTO friendships (requester_id, addressee_id) SELECT id, id FROM users",
            "UPDATE users SET activity_visibility = 'public'",
            "UPDATE comment_reports SET reason = 'unknown'",
        ] {
            assert!(db.execute(invalid).await.is_err(), "{invalid}");
        }
        success(command(url, "--purge-source").arg("anilist").output().unwrap());
        let text: String = sqlx::query_scalar("SELECT text FROM comments")
            .fetch_one(&mut *db).await.unwrap();
        assert_eq!(text, "Mi comentario");

        revert_to(db, url, 14).await;
        let restored: bool = sqlx::query_scalar(
            "SELECT to_regclass('comments') IS NULL AND to_regclass('friendships') IS NULL
                AND to_regclass('blocks') IS NULL AND to_regclass('comment_reports') IS NULL
                AND (SELECT count(*) FROM users) = 2 AND (SELECT title FROM entries) = 'Serie'
                AND NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_name = 'users'
                    AND column_name IN ('suspended_at', 'activity_visibility'))",
        ).fetch_one(&mut *db).await.unwrap();
        assert!(restored);
        success(command(url, "--migrate").output().unwrap());
    }).await;
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con permiso CREATEDB"]
async fn forum_adds_tables_and_keeps_its_copy_through_purge_and_revert() {
    with_database(async |db, url| {
        success(command(url, "--migrate").output().unwrap());
        revert_to(db, url, 15).await;
        db.execute(
            "INSERT INTO users (id, email, username) VALUES
                (gen_random_uuid(), 'a@example.com', 'ana'),
                (gen_random_uuid(), 'b@example.com', 'bea');
             INSERT INTO entries (id, user_id, title, type, status, external_source, external_id)
             SELECT gen_random_uuid(), id, 'Serie', 'anime', 'completed', 'anilist', '12'
             FROM users WHERE username = 'ana'",
        )
        .await
        .unwrap();
        success(command(url, "--migrate").output().unwrap());

        db.execute(
            "INSERT INTO forum_posts (user_id, section, title, text, work_type, work_source,
                work_external_id, work_title, work_cover)
             SELECT u.id, 'questions', '¿Empiezo?', 'Va de una serie.', 'anime', 'anilist',
                '12', 'Serie', '/api/v1/external/images/trakt/portada.webp'
             FROM users u WHERE u.username = 'ana';
             INSERT INTO forum_posts (user_id, section, title, text)
             SELECT u.id, 'games', 'Sin obra', '' FROM users u WHERE u.username = 'bea';
             INSERT INTO forum_replies (post_id, user_id, text)
             SELECT p.id, u.id, 'Yo también' FROM forum_posts p, users u
             WHERE u.username = 'bea' AND p.section = 'questions';
             INSERT INTO forum_votes (post_id, user_id)
             SELECT p.id, u.id FROM forum_posts p, users u
             WHERE u.username = 'bea' AND p.section = 'questions';
             INSERT INTO forum_reports (target_id, kind, post_id, post_title, reporter_id,
                author_id, text, reason)
             SELECT p.id, 'post', p.id, p.title, b.id, p.user_id, p.title, 'spam'
             FROM forum_posts p, users b
             WHERE b.username = 'bea' AND p.section = 'questions'",
        )
        .await
        .unwrap();
        // Lo que la API anterior ya sabía leer sigue igual.
        let untouched: (String, String) = sqlx::query_as(
            "SELECT (SELECT title FROM entries), (SELECT username FROM users WHERE username = 'bea')",
        )
        .fetch_one(&mut *db)
        .await
        .unwrap();
        assert_eq!(untouched, ("Serie".to_owned(), "bea".to_owned()));
        // La obra va entera o no va; la portada puede faltar.
        for invalid in [
            "UPDATE forum_posts SET work_type = 'anime' WHERE work_title IS NULL",
            "UPDATE forum_posts SET work_source = NULL WHERE work_type IS NOT NULL",
            "UPDATE forum_posts SET work_external_id = NULL WHERE work_title IS NOT NULL",
            "UPDATE forum_posts SET section = 'general'",
            "UPDATE forum_posts SET title = ''",
            "UPDATE forum_posts SET text = repeat('x', 4001)",
            "INSERT INTO forum_replies (post_id, user_id, text)
                SELECT id, user_id, '' FROM forum_posts",
            "INSERT INTO forum_votes (post_id, user_id) SELECT post_id, user_id FROM forum_votes",
            "INSERT INTO forum_reports (target_id, kind, post_id, post_title, reporter_id,
                author_id, text, reason)
             SELECT target_id, 'comment', post_id, post_title, reporter_id, author_id, 'x', reason
             FROM forum_reports",
            "UPDATE forum_reports SET reason = 'unknown'",
        ] {
            assert!(db.execute(invalid).await.is_err(), "{invalid}");
        }
        // La copia sobrevive a la retirada de la fuente, como la de un comentario.
        success(command(url, "--purge-source").arg("anilist").output().unwrap());
        let kept: (String, String) = sqlx::query_as(
            "SELECT work_title, work_cover FROM forum_posts WHERE work_title IS NOT NULL",
        )
        .fetch_one(&mut *db)
        .await
        .unwrap();
        assert_eq!(
            kept,
            (
                "Serie".to_owned(),
                "/api/v1/external/images/trakt/portada.webp".to_owned()
            )
        );
        // Borrar la publicación se lleva respuestas y votos; la denuncia se queda.
        db.execute("DELETE FROM forum_posts WHERE section = 'questions'")
            .await
            .unwrap();
        let left: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM forum_replies), (SELECT count(*) FROM forum_votes),
                (SELECT count(*) FROM forum_reports)",
        )
        .fetch_one(&mut *db)
        .await
        .unwrap();
        assert_eq!(left, (0, 0, 1));
        // Borrar la cuenta se lleva todo lo suyo.
        db.execute("DELETE FROM users WHERE username = 'bea'")
            .await
            .unwrap();
        let left: i64 =
            sqlx::query_scalar("SELECT (SELECT count(*) FROM forum_reports)")
                .fetch_one(&mut *db)
                .await
                .unwrap();
        assert_eq!(left, 0);

        revert_to(db, url, 15).await;
        let restored: bool = sqlx::query_scalar(
            "SELECT to_regclass('forum_posts') IS NULL AND to_regclass('forum_replies') IS NULL
                AND to_regclass('forum_votes') IS NULL AND to_regclass('forum_reports') IS NULL
                AND (SELECT count(*) FROM users) = 1 AND (SELECT title FROM entries) = 'Serie'",
        )
        .fetch_one(&mut *db)
        .await
        .unwrap();
        assert!(restored);
        success(command(url, "--migrate").output().unwrap());
    })
    .await;
}
