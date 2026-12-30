//! Presupuesto mensual y diario de GlyphAI, y topes de peticiones por usuario.
//! Cada intento reserva los bytes del cuerpo como tokens de entrada y el máximo de salida.
//!
//! Cada petición que llega al modelo (un mensaje de chat, unas recomendaciones, un
//! análisis de YouTube o una importación) cuenta una vez, en ventanas móviles.

use std::{env, time::Duration};

use axum::http::StatusCode;
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::error::ApiError;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const MINUTE: Duration = Duration::from_secs(60);

pub(crate) const CHAT: &str = "chat";
pub(crate) const RECOMMENDATIONS: &str = "recommendations";
pub(crate) const YOUTUBE: &str = "youtube";
pub(crate) const IMPORT: &str = "import";

/// Cada análisis gasta cientos de unidades de la cuota diaria de la API de YouTube, que
/// es común a toda la aplicación.
const YOUTUBE_DAILY_LIMIT: i64 = 5;

/// Lee un tope del entorno: sin valor usa `default`; `0` lo desactiva.
fn limit(name: &str, default: i64) -> Option<i64> {
    match env::var(name) {
        Ok(value) => match value.trim().parse::<i64>() {
            Ok(0) => None,
            Ok(limit) if limit > 0 => Some(limit),
            _ => {
                eprintln!("{name} no es un entero positivo; se usa {default}");
                Some(default)
            }
        },
        Err(_) => Some(default),
    }
}

/// Cuenta una petición del usuario o la rechaza con 429 si ya agotó alguno de los topes.
async fn consume(db: &mut PgConnection, user: Uuid, kind: &str) -> Result<Uuid, ApiError> {
    let id = Uuid::new_v4();
    let daily = limit("GLYPHAI_DAILY_LIMIT", 30);
    let per_minute = limit("GLYPHAI_MINUTE_LIMIT", 5);
    // El cupo de YouTube se cuenta aunque los topes generales estén desactivados.
    if daily.is_none() && per_minute.is_none() && kind != YOUTUBE {
        return Ok(id);
    }
    check_limits(db, user, daily, per_minute).await?;
    sqlx::query("INSERT INTO ai_usage (id, user_id, kind) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(user)
        .bind(kind)
        .execute(&mut *db)
        .await?;
    Ok(id)
}

async fn check_limits(
    db: &mut PgConnection,
    user: Uuid,
    daily: Option<i64>,
    per_minute: Option<i64>,
) -> Result<(), ApiError> {
    // El diario va primero: si se agotan los dos, su espera es la que manda.
    for (window, limit, message) in [
        (DAY, daily, exhausted as fn(i64, f64) -> String),
        (MINUTE, per_minute, too_fast),
    ] {
        let Some(limit) = limit else { continue };
        let (used, wait_seconds) = usage(db, user, window).await?;
        if used >= limit {
            return Err(ApiError::Provider(
                StatusCode::TOO_MANY_REQUESTS,
                message(limit, wait_seconds.unwrap_or_default()),
            ));
        }
    }
    Ok(())
}

/// Cuenta el análisis de YouTube al empezar: gasta la cuota de la API de YouTube aunque
/// no encuentre vídeos y no llegue al modelo.
pub(crate) async fn count_youtube(db: &PgPool, user: Uuid) -> Result<Uuid, ApiError> {
    let mut tx = db.begin().await?;
    lock(&mut tx).await?;
    let (used,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ai_usage
         WHERE user_id = $1 AND kind = $2 AND created_at > now() - interval '24 hours'",
    )
    .bind(user)
    .bind(YOUTUBE)
    .fetch_one(&mut *tx)
    .await?;
    if used >= YOUTUBE_DAILY_LIMIT {
        return Err(ApiError::Provider(
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "Has llegado al límite de {YOUTUBE_DAILY_LIMIT} análisis de YouTube en 24 horas. Vuelve a intentarlo mañana."
            ),
        ));
    }
    let id = consume(&mut tx, user, YOUTUBE).await?;
    tx.commit().await?;
    Ok(id)
}

/// Serializa las reservas de gasto y la cuota de los usuarios en toda la aplicación.
async fn lock(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(17491, 1)")
        .execute(db)
        .await?;
    Ok(())
}

/// Peticiones del usuario en la ventana y segundos hasta que caduca la más antigua.
async fn usage(
    db: &mut PgConnection,
    user: Uuid,
    window: Duration,
) -> Result<(i64, Option<f64>), sqlx::Error> {
    sqlx::query_as(
        "SELECT count(*),
                EXTRACT(EPOCH FROM min(created_at) + make_interval(secs => $2) - now())::float8
         FROM ai_usage
         WHERE user_id = $1 AND created_at > now() - make_interval(secs => $2)",
    )
    .bind(user)
    .bind(window.as_secs_f64())
    .fetch_one(db)
    .await
}

fn too_fast(limit: i64, wait_seconds: f64) -> String {
    let seconds = wait_seconds.ceil().max(1.0) as i64;
    format!(
        "Vas muy rápido: GlyphAI admite {limit} peticiones por minuto. Espera {seconds} s y vuelve a intentarlo."
    )
}

fn exhausted(limit: i64, wait_seconds: f64) -> String {
    let minutes = (wait_seconds / 60.0).ceil().max(1.0) as i64;
    let wait = if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h", (minutes + 59) / 60)
    };
    format!(
        "Has llegado al límite de {limit} peticiones a GlyphAI en 24 horas. Podrás volver a usarlo dentro de {wait}."
    )
}

pub(crate) const PAUSED: &str =
    "GlyphAI está en pausa para todos hasta el mes que viene. Puedes conectar tu propio asistente.";

/// Distinto de la pausa mensual: la ventana es de 24 horas y se recupera sola.
pub(crate) const DAILY_CAPPED: &str =
    "GlyphAI ha llegado a su tope de gasto diario. Vuelve a intentarlo mañana.";

#[derive(Clone, Copy)]
struct Prices {
    input: Decimal,
    output: Decimal,
}

fn amount(value: Option<String>, default: Decimal, allow_zero: bool) -> Decimal {
    // Dejamos precisión para multiplicar por los tokens y dividir por un millón.
    value
        .and_then(|s| Decimal::from_str_exact(s.trim()).ok())
        .map(|n| n.normalize())
        .filter(|n| {
            (*n > Decimal::ZERO || (allow_zero && n.is_zero()))
                && n.scale() <= 16
                && *n <= Decimal::from(u32::MAX)
        })
        .unwrap_or(default)
}

fn monthly_budget(value: Option<String>) -> Decimal {
    // Comparamos USD y EUR 1:1. Mientras el euro valga más, paramos algo antes.
    amount(value, Decimal::from(15), true)
}

fn budget() -> Decimal {
    monthly_budget(env::var("GLYPHAI_MONTHLY_BUDGET").ok())
}

/// Tope de gasto en 24 horas: de toda la aplicación y de cada persona. `0` no deja gastar.
#[derive(Clone, Copy)]
struct DailyCaps {
    total: Decimal,
    user: Decimal,
}

impl DailyCaps {
    fn load() -> Self {
        let cap = |name, default| amount(env::var(name).ok(), Decimal::from(default), true);
        Self {
            total: cap("GLYPHAI_DAILY_BUDGET", 2),
            user: cap("GLYPHAI_USER_DAILY_BUDGET", 1),
        }
    }
}

/// Gasto de las últimas 24 horas: el de toda la aplicación y el del usuario.
async fn spent_last_day(
    db: &mut PgConnection,
    user: Uuid,
) -> Result<(Decimal, Decimal), sqlx::Error> {
    sqlx::query_as(
        "SELECT coalesce(sum(cost_usd), 0),
                coalesce(sum(cost_usd) FILTER (WHERE user_id = $1), 0)
         FROM ai_calls WHERE created_at > now() - interval '24 hours'",
    )
    .bind(user)
    .fetch_one(db)
    .await
}

impl Prices {
    fn load() -> Self {
        Self {
            input: amount(
                env::var("GLYPHAI_INPUT_PRICE").ok(),
                Decimal::new(110, 2),
                false,
            ),
            output: amount(
                env::var("GLYPHAI_OUTPUT_PRICE").ok(),
                Decimal::new(550, 2),
                false,
            ),
        }
    }

    fn cost(self, input: i64, output: i64) -> Decimal {
        (self.input * Decimal::from(input) + self.output * Decimal::from(output))
            / Decimal::from(1_000_000)
    }
}

async fn spent(
    db: &mut PgConnection,
    at: chrono::DateTime<chrono::Utc>,
) -> Result<Decimal, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(sum(cost_usd), 0) FROM ai_calls
         WHERE created_at >= date_trunc('month', $1::timestamptz, 'Europe/Madrid')
           AND created_at < (date_trunc('month', $1::timestamptz AT TIME ZONE 'Europe/Madrid')
                             + interval '1 month') AT TIME ZONE 'Europe/Madrid'",
    )
    .bind(at)
    .fetch_one(db)
    .await?)
}

/// Rechazo temprano, antes incluso de consultar YouTube. La reserva vuelve a comprobarlo bajo bloqueo.
pub(crate) async fn check_budget(db: &PgPool, user: Uuid) -> Result<(), ApiError> {
    let cap = budget();
    let mut db = db.acquire().await?;
    if cap.is_zero() || spent(&mut db, chrono::Utc::now()).await? >= cap {
        return Err(ApiError::GlyphAiPaused);
    }
    let daily = DailyCaps::load();
    let (total, own) = spent_last_day(&mut db, user).await?;
    if total >= daily.total || own >= daily.user {
        return Err(ApiError::GlyphAiDailyCap);
    }
    Ok(())
}

pub(crate) struct RequestBudget {
    db: PgPool,
    user: Uuid,
    kind: &'static str,
    first: bool,
    cap: Decimal,
    daily: DailyCaps,
    prices: Prices,
}

impl RequestBudget {
    pub(crate) fn new(db: &PgPool, user: Uuid, kind: &'static str) -> Self {
        Self {
            db: db.clone(),
            user,
            kind,
            first: true,
            cap: budget(),
            daily: DailyCaps::load(),
            prices: Prices::load(),
        }
    }

    /// Para peticiones cuya cuota ya se contó antes de llegar al modelo.
    pub(crate) fn already_counted(mut self) -> Self {
        self.first = false;
        self
    }

    pub(crate) async fn reserve(
        &mut self,
        model: &str,
        bytes: usize,
        max_tokens: u32,
    ) -> Result<Reservation, ApiError> {
        let input = i64::try_from(bytes).map_err(|_| ApiError::Internal)?;
        let output = i64::from(max_tokens);
        let cost = self.prices.cost(input, output);
        let mut tx = self.db.begin().await?;
        // El bloqueo global serializa también la cuota del usuario. Leer el reloj después de esperar
        // evita asignar al mes anterior una llamada que se admite justo a medianoche.
        lock(&mut tx).await?;
        let now = chrono::Utc::now();
        if self.cap.is_zero() || spent(&mut tx, now).await? + cost > self.cap {
            return Err(ApiError::GlyphAiPaused);
        }
        // Bajo el mismo bloqueo: dos peticiones a la vez no pueden pasar las dos del tope.
        let (total, own) = spent_last_day(&mut tx, self.user).await?;
        if total + cost > self.daily.total || own + cost > self.daily.user {
            return Err(ApiError::GlyphAiDailyCap);
        }
        if self.first {
            consume(&mut tx, self.user, self.kind).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ai_calls
             (id, user_id, kind, model, input_tokens, output_tokens, cost_usd, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(self.user)
        .bind(self.kind)
        .bind(model)
        .bind(input)
        .bind(output)
        .bind(cost)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.first = false;
        Ok(Reservation {
            db: self.db.clone(),
            id,
            prices: self.prices,
        })
    }
}

/// Sin uso completo (incluidos cortes y cancelaciones) queda el máximo reservado.
pub(crate) struct Reservation {
    db: PgPool,
    id: Uuid,
    prices: Prices,
}

impl Reservation {
    /// El proveedor rechazó la llamada sin ejecutar el modelo, así que no hay gasto.
    pub(crate) async fn release(&self) {
        self.settle(Some(0), Some(0)).await;
    }

    pub(crate) async fn settle(&self, input: Option<i64>, output: Option<i64>) {
        if let (Some(i), Some(o)) = (input, output)
            && i >= 0
            && o >= 0
            && let Err(error) = sqlx::query(
                "UPDATE ai_calls SET input_tokens=$2,output_tokens=$3,cost_usd=$4 WHERE id=$1",
            )
            .bind(self.id)
            .bind(i)
            .bind(o)
            .bind(self.prices.cost(i, o))
            .execute(&self.db)
            .await
        {
            eprintln!(
                "GlyphAI: se conserva la reserva al fallar la actualización del coste: {error}"
            );
        }
    }
}

#[cfg(test)]
#[path = "ai_quota_tests.rs"]
mod tests;
