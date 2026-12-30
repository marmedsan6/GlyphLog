//! Formato público de los errores PostgreSQL que FastAPI incluye en un lote.

use serde::Serialize;
use sqlx::postgres::PgDatabaseError;
use uuid::Uuid;

use crate::{collection::EntryCreate, import_input::python_repr};

const DUPLICATE_QUERY: &str = "SELECT entries.id, entries.user_id, entries.title, entries.type, entries.status, entries.rating, entries.year, entries.notes, entries.cover_image, entries.genres, entries.progress_unit, entries.progress_total, entries.current_progress, entries.created_at, entries.updated_at \nFROM entries \nWHERE lower(entries.title) = $1::VARCHAR AND entries.user_id = $2::UUID";
const INSERT_QUERY: &str = "INSERT INTO entries (id, user_id, title, type, status, rating, year, notes, cover_image, progress_unit, progress_total, current_progress) VALUES ($1::UUID, $2::UUID, $3::VARCHAR, $4::entry_type, $5::entry_status, $6::NUMERIC(3, 1), $7::INTEGER, $8::VARCHAR, $9::VARCHAR, $10::progress_unit, $11::NUMERIC(10, 2), $12::NUMERIC(10, 2)) RETURNING entries.created_at, entries.updated_at";

pub(crate) fn lookup(error: &sqlx::Error, title: &str, user: Uuid) -> String {
    format_pg(error, DUPLICATE_QUERY, || lookup_params(title, user))
}

pub(crate) fn aborted_lookup(title: &str, user: Uuid) -> String {
    format_driver(
        "Error",
        "InFailedSQLTransactionError",
        "current transaction is aborted, commands ignored until end of transaction block",
        DUPLICATE_QUERY,
        &lookup_params(title, user),
        "dbapi",
    )
}

pub(crate) fn insert(error: &sqlx::Error, id: Uuid, user: Uuid, entry: &EntryCreate) -> String {
    format_pg(error, INSERT_QUERY, || {
        [
            format!("UUID('{id}')"),
            format!("UUID('{user}')"),
            python_repr(&entry.title),
            repr_enum(entry.entry_type),
            repr_enum(entry.status),
            repr_float(entry.rating),
            or_none(entry.year.map(|year| year.to_string())),
            or_none(entry.notes.as_deref().map(python_repr)),
            or_none(entry.cover_image.as_deref().map(python_repr)),
            repr_enum(entry.progress_unit),
            repr_float(entry.progress_total),
            repr_float(Some(entry.current_progress.unwrap_or_default())),
        ]
        .join(", ")
    })
}

pub(crate) fn pending_rollback(original: &str) -> String {
    format!(
        "This Session's transaction has been rolled back due to a previous exception during flush. To begin a new transaction with this Session, first issue Session.rollback(). Original exception was: {original} (Background on this error at: https://sqlalche.me/e/20/7s2a)"
    )
}

pub(crate) fn is_integrity_error(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code.starts_with("23"))
}

fn lookup_params(title: &str, user: Uuid) -> String {
    format!("{}, UUID('{user}')", python_repr(title))
}

fn format_pg(error: &sqlx::Error, sql: &str, params: impl FnOnce() -> String) -> String {
    let Some(error) = error
        .as_database_error()
        .and_then(|error| error.try_downcast_ref::<PgDatabaseError>())
    else {
        return error.to_string();
    };
    let class = match error.code() {
        "22003" => "NumericValueOutOfRangeError",
        "22021" => "CharacterNotInRepertoireError",
        "22001" => "StringDataRightTruncationError",
        "22P02" => "InvalidTextRepresentationError",
        "23502" => "NotNullViolationError",
        "23503" => "ForeignKeyViolationError",
        "23505" => "UniqueViolationError",
        "23514" => "CheckViolationError",
        "25P02" => "InFailedSQLTransactionError",
        _ => return error.message().to_owned(),
    };
    let (kind, link) = if error.code().starts_with("23") {
        ("IntegrityError", "gkpj")
    } else {
        ("Error", "dbapi")
    };
    let message = error.detail().map_or_else(
        || error.message().to_owned(),
        |detail| format!("{}\nDETAIL:  {detail}", error.message()),
    );
    format_driver(kind, class, &message, sql, &params(), link)
}

fn format_driver(
    kind: &str,
    class: &str,
    message: &str,
    sql: &str,
    params: &str,
    link: &str,
) -> String {
    format!(
        "(sqlalchemy.dialects.postgresql.asyncpg.{kind}) <class 'asyncpg.exceptions.{class}'>: {message}\n[SQL: {sql}]\n[parameters: ({params})]\n(Background on this error at: https://sqlalche.me/e/20/{link})"
    )
}

fn repr_enum(value: impl Serialize) -> String {
    let enum_value = serde_json::to_value(value).expect("enum serializable");
    python_repr(enum_value.as_str().expect("enum de texto"))
}

fn repr_float(value: Option<f64>) -> String {
    or_none(value.map(|value| {
        let value = format!("{value:?}");
        value.split_once('e').map_or_else(
            || value.clone(),
            |(number, exponent)| format!("{number}e{:+03}", exponent.parse::<i32>().unwrap()),
        )
    }))
}

fn or_none(value: Option<String>) -> String {
    value.unwrap_or_else(|| "None".into())
}
