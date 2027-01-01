use crate::{
    chat_bedrock::ToolCall,
    entry_repository::EntryType,
    error::ApiError,
    external_search::ExternalSearchService,
    listing_service::{ListingQuery, slugs},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

pub(crate) fn definition() -> Value {
    json!({"name":"list_catalog",
    "description":"Consulta obras por popularidad para un año, un mes o una temporada. Solo lectura. Usa como máximo cinco consultas distintas por mensaje. Ejemplo para juegos de terror de 2025: {\"type\":\"game\",\"year\":2025,\"genre\":\"horror\"}. Devuelve los títulos visibles o explica por qué no hay tarjetas.",
    "input_schema":{"type":"object","additionalProperties":false,"required":["type","year"],"properties":{
        "type":{"type":"string","enum":["anime","manga","game","series","movie"]},
        "year":{"type":"integer","minimum":1950},
        "season":{"type":"string","enum":["winter","spring","summer","fall"]},
        "month":{"type":"integer","minimum":1,"maximum":12},
        "genre":{"type":"string","enum":slugs()}
    }}})
}

pub(crate) async fn execute(
    catalog: &ExternalSearchService,
    db: &PgPool,
    user: Uuid,
    call: &ToolCall,
) -> (String, Option<ListingQuery>) {
    let Ok(q) = serde_json::from_value::<ListingQuery>(call.input.clone()) else {
        return (
            "Indica un tipo y un año válidos y revisa los filtros.".into(),
            None,
        );
    };
    let page = match catalog.listing(db, user, &q, 1).await {
        Ok(p) if p.items.is_empty() => {
            return (
                "No hay resultados para ese periodo y esos filtros.".into(),
                None,
            );
        }
        Ok(p) => p,
        Err(ApiError::Invalid(reason)) => return (reason, None),
        Err(_) => {
            return (
                "No se ha podido consultar el catálogo. Inténtalo más tarde.".into(),
                None,
            );
        }
    };
    let titles=page.items.iter().map(|item|json!({"título":item.title.chars().take(120).collect::<String>(),"año":item.year,"en_colección":item.entry_id.is_some()})).collect::<Vec<_>>();
    let hint = if q.month.is_some() || q.season.is_some() {
        ""
    } else if q.r#type == EntryType::Anime {
        " Ofrece filtrar por mes, temporada o género."
    } else {
        " Ofrece filtrar por mes o género."
    };
    let data = json!({"consulta":q,"hay_más":page.has_more,"títulos":titles});
    (
        format!(
            "El usuario ve las tarjetas debajo de tu respuesta. No nombres las obras.{hint} Datos del catálogo: {data}"
        ),
        Some(q),
    )
}
