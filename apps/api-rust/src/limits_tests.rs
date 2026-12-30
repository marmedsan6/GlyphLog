//! Topes que acotan la memoria: entradas por cuenta, tamaño de la exportación y lecturas
//! resumidas en la consulta.

use chrono::{TimeDelta, Utc};
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    account_data_repository,
    collection::EntryCreate,
    collection_service,
    entry_repository::{self, EntryType},
    error::ApiError,
    home_repository,
    support_tests::{database, new_user},
};

async fn fill(db: &PgPool, user: Uuid, count: i64) {
    sqlx::query(
        "INSERT INTO entries (id, user_id, title, type, status)
         SELECT gen_random_uuid(), $1, 'relleno ' || g, 'game', 'watching'
         FROM generate_series(1, $2) g",
    )
    .bind(user)
    .bind(count)
    .execute(db)
    .await
    .unwrap();
}

fn game(title: &str) -> EntryCreate {
    let fields = [("title", title), ("type", "game"), ("status", "watching")];
    EntryCreate::parse(
        fields
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
    )
    .unwrap()
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_account_cannot_pass_the_entry_cap_even_with_two_creations_at_once() {
    let db = database().await;
    let user = new_user(&db).await;
    fill(&db, user, entry_repository::max_entries() - 1).await;

    let create = async |title: &str| {
        let mut tx = db.begin().await.unwrap();
        let result = collection_service::create_owned(&mut tx, user, "web", game(title)).await;
        if result.is_ok() {
            tx.commit().await.unwrap();
        }
        result.map(|_| ())
    };
    let (first, second) = tokio::join!(create("Primero"), create("Segundo"));
    let rejected: Vec<_> = [first, second]
        .into_iter()
        .filter_map(Result::err)
        .collect();
    assert!(
        matches!(&rejected[..], [ApiError::Invalid(detail)] if detail.contains("máximo de 5000")),
        "{rejected:?}"
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_export_over_the_size_cap_does_not_leave_postgresql() {
    let db = database().await;
    let user = new_user(&db).await;
    fill(&db, user, 3).await;
    let mut conn = db.acquire().await.unwrap();

    let over = account_data_repository::export(&mut conn, user, 100)
        .await
        .unwrap();
    assert_eq!(over, Some(None));
    let within = account_data_repository::export(&mut conn, user, 1_000_000)
        .await
        .unwrap();
    assert!(within.flatten().unwrap().contains("relleno 3"));
    let nobody = account_data_repository::export(&mut conn, Uuid::new_v4(), 100)
        .await
        .unwrap();
    assert_eq!(nobody, None);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_pace_is_read_already_added_up_by_day_and_unit() {
    let db = database().await;
    let user = new_user(&db).await;
    fill(&db, user, 1).await;
    // Mediodía en Madrid: los dos avances caen el mismo día.
    let noon = "2026-12-10T11:00:00Z"
        .parse::<chrono::DateTime<Utc>>()
        .unwrap();
    for (previous, current, kind, at) in [
        (0, 2, "update", noon),
        (2, 5, "update", noon + TimeDelta::minutes(5)),
        (5, 1, "update", noon + TimeDelta::minutes(10)),
        (1, 0, "reset", noon + TimeDelta::minutes(15)),
    ] {
        sqlx::query(
            "INSERT INTO progress_events
                (id, entry_id, user_id, previous_value, current_value, unit, source, event_type,
                    recorded_at)
             SELECT gen_random_uuid(), id, user_id, $2, $3, 'hours', 'web',
                    $4::progress_event_type, $5
             FROM entries WHERE user_id = $1",
        )
        .bind(user)
        .bind(previous)
        .bind(current)
        .bind(kind)
        .bind(at)
        .execute(&db)
        .await
        .unwrap();
    }
    let mut conn = db.acquire().await.unwrap();
    let events = home_repository::events_since(&mut conn, user, noon - TimeDelta::days(1))
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].current_value, Decimal::from(5));
    assert_eq!(events[0].recorded_at, noon);
    let library = home_repository::entries(&mut conn, user, home_repository::Shown::Home)
        .await
        .unwrap();
    assert_eq!(library[0].kind, EntryType::Game);
}
