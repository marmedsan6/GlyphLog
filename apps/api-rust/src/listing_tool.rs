use crate::{
    chat_bedrock::ToolCall,
    entry_repository::EntryType,
    error::ApiError,
    external_search::ExternalSearchService,
    listing_service::{ListingQuery, ListingSource, slugs},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

pub(crate) fn definitions() -> [Value; 3] {
    let kind = json!({"type":"string","enum":["anime","manga","game","series","movie"]});
    [
        json!({"name":"list_catalog",
        "description":"Consulta obras por popularidad para un año, un mes o una temporada. Solo lectura. Usa como máximo cinco consultas distintas por mensaje. Ejemplo para juegos de terror de 2025: {\"type\":\"game\",\"year\":2025,\"genre\":\"horror\"}. Devuelve los títulos visibles o explica por qué no hay tarjetas.",
        "input_schema":{"type":"object","additionalProperties":false,"required":["type","year"],"properties":{
            "type":kind,
            "year":{"type":"integer","minimum":1950},
            "season":{"type":"string","enum":["winter","spring","summer","fall"]},
            "month":{"type":"integer","minimum":1,"maximum":12},
            "genre":{"type":"string","enum":slugs()}
        }}}),
        json!({"name":"list_collection",
        "description":"Muestra tarjetas de la colección por nota con el total o indica que no hay resultados. Solo lectura. La temporada requiere anime y año de estreno. Máximo cinco listados entre ambas fuentes por mensaje.",
        "input_schema":{"type":"object","additionalProperties":false,"required":["type"],"properties":{
            "type":kind,"year":{"type":"integer"},"season":{"type":"string","enum":["winter","spring","summer","fall"]},
            "status":{"type":"string","enum":["watching","completed","on_hold","dropped","plan_to_watch"]}
        }}}),
        json!({"name":"find_work",
        "description":"Úsala siempre que el usuario describa una obra sin decir su título, antes de responder. Comprueba en la colección y el catálogo la obra que crees que es. Envía solo esa si la reconoces; envía dos o tres, de mayor a menor probabilidad, únicamente si dudas entre ellas. Usa el año de estreno. Devuelve títulos confirmados, falta de coincidencias o fallo del catálogo. Solo lectura.",
        "input_schema":{"type":"object","additionalProperties":false,"required":["candidates"],"properties":{
            "candidates":{"type":"array","minItems":1,"maxItems":3,"items":{"type":"object","additionalProperties":false,
                "required":["title","type","year"],"properties":{"title":{"type":"string","minLength":1,"maxLength":300},"type":kind,"year":{"type":"integer"}}}}
        }}}),
    ]
}

pub(crate) async fn execute(
    catalog: &ExternalSearchService,
    db: &PgPool,
    user: Uuid,
    call: &ToolCall,
) -> (String, Option<ListingQuery>) {
    let Ok(mut q) = serde_json::from_value::<ListingQuery>(call.input.clone()) else {
        return (
            "Indica un tipo y un año válidos y revisa los filtros.".into(),
            None,
        );
    };
    if call.input.get("source").is_some() {
        return ("La herramienta ya determina la fuente.".into(), None);
    }
    if call.name == "list_collection" {
        q.source = ListingSource::Collection;
    }
    let page = match catalog.listing(db, user, &q, 1).await {
        Ok(p) if p.items.is_empty() => {
            return (
                if q.source == ListingSource::Collection {
                    "No hay obras en la colección con esos filtros."
                } else {
                    "No hay resultados para ese periodo y esos filtros."
                }
                .into(),
                None,
            );
        }
        Ok(p) => p,
        Err(ApiError::Invalid(reason)) => return (reason, None),
        Err(_) if q.source == ListingSource::Collection => {
            return ("No se ha podido consultar la colección.".into(), None);
        }
        Err(_) => {
            return (
                "No se ha podido consultar el catálogo. Inténtalo más tarde.".into(),
                None,
            );
        }
    };
    let titles=page.items.iter().map(|item|json!({"título":item.title.chars().take(120).collect::<String>(),"año":item.year,"en_colección":item.entry_id.is_some()})).collect::<Vec<_>>();
    if let Some(total) = page.total {
        let data = json!({"consulta":q,"total":total,"hay_más":page.has_more,"títulos":titles});
        return (
            format!(
                "El usuario ve las tarjetas debajo de tu respuesta. No nombres las obras. Datos de la colección: {data}"
            ),
            Some(q),
        );
    }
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
