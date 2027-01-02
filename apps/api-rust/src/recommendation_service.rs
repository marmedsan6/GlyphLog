//! Generación y enriquecimiento de recomendaciones sin escrituras en la colección.

use axum::http::StatusCode;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use std::{cmp::Reverse, collections::HashMap, fmt::Write};
use uuid::Uuid;

use crate::{
    ai_quota::{self, RequestBudget},
    collection_turn,
    entry_repository::{self, EntryStatus, EntryType},
    error::ApiError,
    external_search::ExternalSearchService,
    import_input::integer,
    llm::{JsonLlm, LlmError},
    profile_repository,
};

const SYSTEM: &str =
    "You are a recommendation engine for anime, manga, videogames, TV series and movies.";
const INVALID_TYPE: &str = "Input should be 'anime', 'manga', 'game', 'series' or 'movie'";
/// Con miles de géneros escritos a mano, la lista iría entera al modelo y a la respuesta.
const MAX_FAVORITE_GENRES: usize = 30;
const INTERNAL: &str = "Error interno al generar recomendaciones";
pub(crate) const UNEXPECTED: &str =
    "El proveedor de IA devolvio una respuesta inesperada. Intentalo de nuevo.";

#[derive(utoipa::ToSchema)]
#[schema(as = GenerateRecommendationsRequest)]
pub(crate) struct Request {
    #[schema(rename = "type")]
    kind: Option<EntryType>,
    #[schema(required = false, default = 10, minimum = 1, maximum = 20)]
    limit: usize,
    #[schema(ignore)]
    strict: bool,
}

impl Request {
    pub(crate) fn parse(body: Value) -> Result<Self, ApiError> {
        let body = body_object(&body)?;
        let kind = match body.get("type") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value
                .as_str()
                .and_then(EntryType::parse)
                .map(Some)
                .ok_or(INVALID_TYPE),
        };
        let limit = body
            .get("limit")
            .map_or(Ok(10), |value| integer(value, 1, 20));
        match (kind, limit) {
            (Ok(kind), Ok(limit)) => Ok(Self {
                kind,
                limit: limit as usize,
                strict: false,
            }),
            (Err(kind), Err(limit)) => Err(ApiError::Invalid(format!("{kind}; {limit}"))),
            (Err(kind), _) => Err(ApiError::Invalid(kind.into())),
            (_, Err(limit)) => Err(ApiError::Invalid(limit)),
        }
    }

    pub(crate) fn for_chat(kind: EntryType) -> Self {
        Self {
            kind: Some(kind),
            limit: 5,
            strict: true,
        }
    }

    pub(crate) fn chat_kind(value: Option<&Value>) -> Result<EntryType, ApiError> {
        let value = value.ok_or_else(|| ApiError::Invalid("Field required".into()))?;
        value
            .as_str()
            .and_then(EntryType::parse)
            .ok_or_else(|| ApiError::Invalid(INVALID_TYPE.into()))
    }
}

pub(crate) fn body_object(body: &Value) -> Result<&serde_json::Map<String, Value>, ApiError> {
    body.as_object().ok_or_else(|| {
        ApiError::Invalid(
            if body.is_null() {
                "Field required"
            } else {
                "Input should be a valid dictionary or object to extract fields from"
            }
            .into(),
        )
    })
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = GenerateRecommendationsResponse)]
pub(crate) struct Response {
    pub(crate) recommendations: Vec<Recommendation>,
    metadata: Metadata,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Recommendation {
    title: String,
    r#type: EntryType,
    #[schema(minimum = 0, maximum = 100)]
    match_percentage: i32,
    reason: String,
    genres: Vec<String>,
    #[schema(required)]
    year: Option<i64>,
    #[schema(required)]
    external_url: Option<String>,
    #[schema(required)]
    cover_image_url: Option<String>,
    similar_to: Vec<String>,
}

impl Response {
    pub(crate) fn chat_text(&self, kind: EntryType) -> String {
        let label = match kind {
            EntryType::Anime => "anime",
            EntryType::Manga => "manga",
            EntryType::Game => "videojuegos",
            EntryType::Series => "series",
            EntryType::Movie => "películas",
        };
        let mut text = format!(
            "Te he recomendado estos {} {label}:",
            self.recommendations.len()
        );
        for rec in &self.recommendations {
            let _ = write!(
                text,
                "\n- {} ({}% match): {}",
                rec.title, rec.match_percentage, rec.reason
            );
        }
        text
    }
}

impl Recommendation {
    fn parse(item: &Value) -> Option<Self> {
        fn optional<T>(
            value: &Value,
            parse: impl FnOnce(&Value) -> Option<T>,
        ) -> Option<Option<T>> {
            if value.is_null() {
                Some(None)
            } else {
                parse(value).map(Some)
            }
        }

        fn strings(value: Option<&Value>) -> Option<Vec<String>> {
            match value {
                None => Some(Vec::new()),
                Some(value) => value
                    .as_array()?
                    .iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect(),
            }
        }

        fn string(value: &Value) -> Option<String> {
            value.as_str().map(str::to_owned)
        }

        Some(Self {
            title: string(&item["title"])?,
            r#type: EntryType::parse(item["type"].as_str()?)?,
            match_percentage: integer(&item["match_percentage"], 0, 100).ok()?,
            reason: string(&item["reason"])?,
            genres: strings(item.get("genres"))?,
            year: optional(&item["year"], |value| {
                integer(value, 1900, 2100).ok().map(i64::from)
            })?,
            // El enlace y la portada solo salen del catálogo. Una URL escrita por el modelo
            // podría llevar datos de la colección a otro servidor o ser un `javascript:`.
            external_url: None,
            cover_image_url: None,
            similar_to: strings(item.get("similar_to"))?,
        })
    }
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = RecommendationMetadata)]
struct Metadata {
    analyzed_entries: usize,
    favorite_genres: Vec<String>,
    #[schema(minimum = 0, maximum = 10)]
    avg_rating: f64,
    #[schema(minimum = 0, maximum = 100)]
    completion_rate: f64,
    #[schema(required)]
    tokens_used: Option<u32>,
    model: String,
}

/// Lo que se le pide al modelo. La colección solo está en memoria mientras dura esta función:
/// el modelo tarda muchos segundos en contestar.
async fn analyze(
    db: &PgPool,
    user_id: Uuid,
    request: &Request,
) -> Result<(Metadata, String, Vec<EntryType>), ApiError> {
    let _turn = collection_turn::read().await?;
    let mut entries = entry_repository::recommendation_entries(db, user_id)
        .await
        .map_err(|_| {
            eprintln!("No se pudo leer la colección para recomendaciones");
            failure(StatusCode::INTERNAL_SERVER_ERROR, INTERNAL)
        })?;
    if request.strict && entries.len() < 5 {
        return Err(ApiError::Invalid(
            "Necesitas al menos 5 entradas en tu colección para recibir recomendaciones.".into(),
        ));
    }
    entries.retain(|entry| request.kind.is_none_or(|kind| entry.r#type == kind));
    let allowed = allowed_types(db, user_id, request).await?;
    if request.strict
        && entries.is_empty()
        && let Some(kind) = request.kind
    {
        return Err(ApiError::Invalid(format!(
            "No tienes entradas de tipo '{}'. Añade alguna antes de pedir recomendaciones de ese tipo.",
            kind.as_str()
        )));
    }
    let mut counts = HashMap::new();
    for genre in entries
        .iter()
        .filter_map(|entry| entry.genres.as_ref())
        .flat_map(|genres| &genres.0)
    {
        *counts.entry(genre).or_insert(0_u32) += 1;
    }
    let mut genres = counts.into_iter().collect::<Vec<_>>();
    genres.sort_unstable_by_key(|&(name, count)| (Reverse(count), name));
    let favorite_genres = genres
        .into_iter()
        .take(MAX_FAVORITE_GENRES)
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let completion_rate = if entries.is_empty() {
        0.0
    } else {
        entries
            .iter()
            .filter(|entry| entry.status == EntryStatus::Completed)
            .count() as f64
            / entries.len() as f64
            * 100.0
    };
    let mut rated = entries
        .iter()
        .filter_map(|entry| entry.rating.map(|rating| (rating, entry)))
        .collect::<Vec<_>>();
    let average = if rated.is_empty() {
        Decimal::ZERO
    } else {
        rated.iter().map(|(rating, _)| rating).sum::<Decimal>() / Decimal::from(rated.len())
    };
    let metadata = Metadata {
        analyzed_entries: entries.len(),
        favorite_genres,
        avg_rating: average.to_f64().unwrap_or_default(),
        completion_rate,
        tokens_used: None,
        model: model_name(JsonLlm::bedrock_model()),
    };
    if !(0.0..=10.0).contains(&metadata.avg_rating) {
        return Err(unexpected_response());
    }
    // sort_by_key es estable, como sorted() de Python cuando empatan los ratings.
    rated.sort_by_key(|(rating, _)| Reverse(*rating));
    let mut formatted = String::new();
    for (index, (rating, entry)) in rated.iter().take(30).enumerate() {
        if index != 0 {
            formatted.push('\n');
        }
        let _ = write!(
            formatted,
            "- {} ({}, {}, {rating:.1}/10",
            entry.title,
            entry.r#type.as_str(),
            entry.status.as_str()
        );
        if let Some(genres) = entry.genres.as_ref().filter(|genres| !genres.0.is_empty()) {
            let _ = write!(formatted, ", genres: {}", genres.0.join(", "));
        }
        formatted.push(')');
    }
    let prompt = prompt(request, &allowed, &metadata, &formatted, average);
    Ok((metadata, prompt, allowed))
}

/// Los tipos que se pueden recomendar. Quien pide uno en concreto lo recibe aunque lo tenga
/// apagado: eso ya no es una sugerencia.
async fn allowed_types(
    db: &PgPool,
    user_id: Uuid,
    request: &Request,
) -> Result<Vec<EntryType>, ApiError> {
    if let Some(kind) = request.kind {
        return Ok(vec![kind]);
    }
    let hidden = profile_repository::hidden_types(db, user_id).await?;
    Ok(EntryType::ALL
        .into_iter()
        .filter(|kind| !hidden.contains(kind))
        .collect())
}

pub(crate) async fn generate(
    db: &PgPool,
    llm: &JsonLlm,
    catalog: &ExternalSearchService,
    user_id: Uuid,
    request: Request,
) -> Result<Response, ApiError> {
    let (metadata, prompt, allowed) = analyze(db, user_id, &request).await?;
    let result = llm
        .invoke_json(
            &mut RequestBudget::new(db, user_id, ai_quota::RECOMMENDATIONS),
            &prompt,
            0.8,
            Some(SYSTEM),
        )
        .await
        .map_err(map_llm_error)?;
    let mut recommendations = result
        .as_array()
        .ok_or_else(unexpected_response)?
        .iter()
        .take(request.limit)
        .filter_map(Recommendation::parse)
        .filter(|rec| request.kind.is_some() || allowed.contains(&rec.r#type))
        .collect::<Vec<_>>();
    for rec in &mut recommendations {
        let matched = catalog.exact_match(&rec.title, rec.r#type, None).await;
        if let Some(matched) = matched {
            rec.external_url = Some(match rec.r#type {
                EntryType::Game => match matched.slug.filter(|slug| !slug.is_empty()) {
                    Some(slug) => format!("https://www.igdb.com/games/{slug}"),
                    None => format!(
                        "https://www.igdb.com/search?type=1&q={}",
                        quote(&matched.title)
                    ),
                },
                EntryType::Series | EntryType::Movie => {
                    format!("https://trakt.tv/search?query={}", quote(&matched.title))
                }
                EntryType::Anime | EntryType::Manga => {
                    format!("https://anilist.co/search/{}", quote(&matched.title))
                }
            });
            rec.cover_image_url = matched.cover_image;
            rec.year = matched.year;
        }
    }
    Ok(Response {
        recommendations,
        metadata,
    })
}

fn quote(title: &str) -> impl std::fmt::Display + '_ {
    // urllib.parse.quote conserva los caracteres sin reserva y las barras.
    const ENCODE: AsciiSet = NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~')
        .remove(b'/');
    utf8_percent_encode(title, &ENCODE)
}

fn model_name(model: String) -> String {
    let lower = model.to_lowercase();
    if lower.contains("haiku") {
        "claude-haiku-4.5".into()
    } else if lower.contains("sonnet") {
        "claude-sonnet-4.5".into()
    } else {
        model
    }
}

fn prompt(
    request: &Request,
    allowed: &[EntryType],
    metadata: &Metadata,
    entries: &str,
    average: Decimal,
) -> String {
    let limit = request.limit;
    let (type_filter, type_rule) = if allowed.len() == EntryType::ALL.len() {
        (
            String::new(),
            "Recommend only the types that appear in the collection.".into(),
        )
    } else {
        let names: Vec<_> = allowed.iter().map(|kind| kind.as_str()).collect();
        // Sin esta regla, Haiku copia los tipos de la colección aunque estén apagados, y al
        // descartarlos después llegan menos títulos de los pedidos.
        (
            format!(" (only {})", names.join(" or ")),
            format!(
                "Allowed types: {}. Every recommendation must be one of them, even if the collection has other types.",
                names.join(", ")
            ),
        )
    };
    let genres = if metadata.favorite_genres.is_empty() {
        "(none detected)".into()
    } else {
        metadata.favorite_genres.join(", ")
    };
    let average = average.round_dp(1);
    format!(
        "Analyze this user's collection and recommend {limit} new titles{type_filter} that match their taste.

USER COLLECTION (sorted by rating DESC):
{entries}

PATTERNS:
- Completion rate: {:.1}%
- Average rating: {average:.1}/10
- Total entries: {}
- Favorite genres: {genres}

Recommend {limit} titles the user hasn't watched/read/played yet.
Prioritize titles similar to their highest-rated entries and matching their favorite genres.
{type_rule}

For each recommendation, provide:
- title (string)
- type (anime | manga | game | series | movie). Japanese animation is anime, films included
- match_percentage (0-100, based on similarity to their taste)
- reason (string, explain WHY this matches their taste, reference specific titles they rated high)
- genres (array of strings)
- similar_to (array of strings, titles from their collection)

Return ONLY a JSON array of recommendations, no additional text.",
        metadata.completion_rate, metadata.analyzed_entries,
    )
}

fn failure(status: StatusCode, detail: impl Into<String>) -> ApiError {
    ApiError::Provider(status, detail.into())
}

fn unexpected_response() -> ApiError {
    failure(StatusCode::BAD_GATEWAY, UNEXPECTED)
}

const SATURATED: &str = "El proveedor de IA (AWS Bedrock) esta saturado o no disponible. Intentalo de nuevo en unos segundos.";

fn map_llm_error(error: LlmError) -> ApiError {
    let detail = match error {
        LlmError::Quota(error) => return error,
        LlmError::BedrockSaturated => SATURATED.into(),
        LlmError::BedrockService(code) => match code.as_str() {
            "ThrottlingException" | "ProvisionedThroughputExceededException" | "ServiceUnavailable"
            | "TooManyRequestsException" | "SlowDown" => SATURATED.into(),
            "AccessDeniedException" | "UnrecognizedClientException" | "ExpiredTokenException"
            | "ValidationException" | "ResourceNotFoundException" | "InsufficientPermissions" | "NoCredential" =>
                format!("El proveedor de IA (AWS Bedrock) no esta bien configurado ({code}). Revisa las credenciales AWS y que el modelo tenga acceso habilitado."),
            _ => format!("El proveedor de IA (AWS Bedrock) fallo con el error {code}."),
        },
        LlmError::BedrockTransport => "No se pudo contactar con el proveedor de IA (AWS Bedrock). Revisa las credenciales AWS en el servidor.".into(),
        LlmError::Http(StatusCode::TOO_MANY_REQUESTS) => "El proveedor de IA (OpenAI) esta saturado. Intentalo de nuevo en unos segundos.".into(),
        LlmError::Http(StatusCode::UNAUTHORIZED) => "El proveedor de IA (OpenAI) rechaza la API key. Revisa OPENAI_API_KEY en el .env.".into(),
        LlmError::Http(status) => format!("El proveedor de IA (OpenAI) respondio con error {}.", status.as_u16()),
        LlmError::Transport => "No se pudo contactar con el proveedor de IA (OpenAI). Revisa OPENAI_BASE_URL y la conexion.".into(),
        LlmError::InvalidJson(_) | LlmError::MissingText => return unexpected_response(),
        LlmError::Configuration | LlmError::MissingField => return failure(StatusCode::INTERNAL_SERVER_ERROR, INTERNAL),
    };
    failure(StatusCode::SERVICE_UNAVAILABLE, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_the_urls_written_by_the_model() {
        let rec = Recommendation::parse(&serde_json::json!({
            "title": "Monster", "type": "anime", "match_percentage": 90, "reason": "Thriller",
            "cover_image_url": "https://evil.example/p.png?d=coleccion",
            "external_url": "javascript:alert(1)"
        }))
        .unwrap();
        assert_eq!(rec.cover_image_url, None);
        assert_eq!(rec.external_url, None);
    }

    #[tokio::test]
    #[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
    async fn the_prompt_ranks_the_taste_of_the_user_and_the_reply_is_filtered() {
        use crate::{
            external_search::CatalogSettings,
            support_tests::{SPEND, database, fake_llm, new_user},
        };
        use std::sync::{Arc, Mutex};

        let _guard = SPEND.lock().await;
        let db = database().await;
        let user = new_user(&db).await;
        for (title, genres) in [
            ("Uno", Some(r#"["Terror", "Drama"]"#)),
            ("Dos", Some(r#"["Drama", "Acción"]"#)),
            ("Tres", None),
        ] {
            sqlx::query(
                "INSERT INTO entries (id, user_id, title, type, status, genres)
                 VALUES ($1, $2, $3, 'anime', 'completed', $4::json)",
            )
            .bind(Uuid::new_v4())
            .bind(user)
            .bind(title)
            .bind(genres)
            .execute(&db)
            .await
            .unwrap();
        }
        let prompts = Arc::new(Mutex::new(Vec::new()));
        let llm = fake_llm({
            let prompts = prompts.clone();
            move |prompt| {
                prompts.lock().unwrap().push(prompt.to_owned());
                let good = |title: &str| {
                    serde_json::json!({"title": title, "type": "anime",
                                       "match_percentage": 80, "reason": "Afín"})
                };
                let broken = serde_json::json!({"title": "Sin porcentaje", "type": "anime"});
                serde_json::json!([good("A"), broken, good("B"), good("C")]).to_string()
            }
        })
        .await;
        let offline = "http://127.0.0.1:9".to_owned();
        let catalog = ExternalSearchService::new(CatalogSettings {
            anilist_url: offline.clone(),
            igdb_base_url: offline.clone(),
            twitch_token_url: offline,
            igdb_client_id: String::new(),
            igdb_client_secret: String::new(),
            ..CatalogSettings::default()
        });
        let ask = |kind: &str| {
            let request = Request::parse(serde_json::json!({"type": kind, "limit": 3})).unwrap();
            generate(&db, &llm, &catalog, user, request)
        };

        let response = ask("anime")
            .await
            .unwrap_or_else(|error| panic!("{error:?}"));
        let titles: Vec<_> = response
            .recommendations
            .iter()
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(titles, ["A", "B"], "tres como mucho y sin las incompletas");
        // Por frecuencia y, a igualdad, por nombre.
        assert_eq!(
            response.metadata.favorite_genres,
            ["Drama", "Acción", "Terror"]
        );
        assert_eq!(response.metadata.analyzed_entries, 3);
        let prompt = prompts.lock().unwrap()[0].clone();
        assert!(
            prompt.contains("Favorite genres: Drama, Acción, Terror"),
            "{prompt}"
        );

        // Sin modo estricto, un tipo sin entradas se recomienda igualmente.
        let response = ask("game")
            .await
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(response.metadata.favorite_genres, Vec::<String>::new());
        assert!(prompts.lock().unwrap()[1].contains("Favorite genres: (none detected)"));

        // Con el anime apagado, «Todos» no lo pide ni lo deja pasar. Pedirlo por su nombre, sí.
        sqlx::query("UPDATE users SET hidden_types = '{anime,movie}' WHERE id = $1")
            .bind(user)
            .execute(&db)
            .await
            .unwrap();
        let request = Request::parse(serde_json::json!({})).unwrap();
        let response = generate(&db, &llm, &catalog, user, request)
            .await
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert!(response.recommendations.is_empty());
        let prompt = prompts.lock().unwrap()[2].clone();
        assert!(
            prompt.contains("10 new titles (only manga or game or series) that"),
            "{prompt}"
        );
        assert!(
            prompt.contains("Allowed types: manga, game, series. Every recommendation"),
            "{prompt}"
        );
        let response = ask("anime")
            .await
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(response.recommendations.len(), 2);
    }
}
