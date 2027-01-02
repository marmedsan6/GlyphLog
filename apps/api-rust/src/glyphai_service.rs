//! Chat con herramientas y persistencia de los resultados de GlyphAI.

use std::{convert::Infallible, env, sync::Arc};

use axum::{
    body::{Body, Bytes},
    http::StatusCode,
};
use futures_util::stream::{self, FuturesUnordered, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::{OnceCell, mpsc};
use uuid::Uuid;

use crate::{
    ai_quota::{self, RequestBudget},
    chat_bedrock::{ChatBedrock, Prepared},
    collection_turn, conversation_repository, conversation_service, entry_repository,
    error::ApiError,
    external_search::ExternalSearchService,
    glyphai_input::ChatRequest,
    glyphai_prompt,
    glyphai_proposals::Proposal,
    glyphai_tools,
    listing_service::{self, ListingItem, ListingQuery, ListingSource},
    llm::{JsonLlm, LlmError},
    profile_repository, recommendation_service,
    youtube_client::YoutubeClient,
    youtube_service,
};

/// Pasos por mensaje: cada llamada al modelo gasta uno y cada tanda de herramientas, otro.
/// Con 20 caben 10 llamadas. Sin un tope bajo, un solo mensaje, que cuenta una vez en el
/// cupo, podría encadenar miles de llamadas de pago.
const RECURSION_LIMIT: usize = 20;
const LIMIT_TEXT: &str =
    "He llegado al máximo de pasos para un solo mensaje. Dime si quieres que siga.";
/// Texto del mensaje si el modelo propone cambios sin escribir nada.
const PROPOSALS_TEXT: &str = "He preparado estos cambios. Revísalos antes de guardarlos.";
const STREAM_ERROR: &str = "Error interno durante el streaming";
const SATURATED: &str =
    "GlyphAI está recibiendo demasiadas peticiones. Espera un minuto y vuelve a intentarlo.";

type ChatClient = Arc<OnceCell<Result<ChatBedrock, LlmError>>>;

pub(crate) async fn chat(
    db: PgPool,
    client: ChatClient,
    user: Uuid,
    request: ChatRequest,
    catalog: Arc<ExternalSearchService>,
) -> Result<Body, ApiError> {
    let first = request.messages.first().ok_or(ApiError::Internal)?;
    let title = request
        .messages
        .iter()
        .find(|message| message.user)
        .unwrap_or(first);
    let last = request.messages.last().ok_or(ApiError::Internal)?;
    if let Some(id) = request.conversation_id {
        conversation_service::find(&db, user, id).await?;
    }
    let system = {
        let _turn = collection_turn::read().await?;
        let limit = glyphai_prompt::CONTEXT_ENTRIES;
        let entries = entry_repository::chat_entries(&db, user, limit).await?;
        glyphai_prompt::build(entries, &profile_repository::hidden_types(&db, user).await?)
    };
    let history = request.history();
    // Antes de reservar: una configuración inválida no debe contar como gasto.
    let steps = StepBudget::from_env().map_err(|error| {
        eprintln!("GlyphAI: {error}");
        ApiError::Internal
    })?;
    let mut budget = RequestBudget::new(&db, user, ai_quota::CHAT);
    let bedrock = client
        .get_or_init(ChatBedrock::from_env)
        .await
        .as_ref()
        .map_err(|_| ApiError::Internal)?;
    let first = bedrock
        .prepare(&mut budget, &system, &history, &glyphai_tools::DEFINITIONS)
        .await?;
    let id =
        conversation_service::resolve(&db, user, request.conversation_id, &title.content).await?;
    conversation_repository::add_message(&db, id, "user", &last.content, None).await?;
    let (sender, receiver) = mpsc::channel(1);
    tokio::spawn(stream_chat(
        db,
        client,
        user,
        id,
        ChatStart {
            catalog,
            system,
            history,
            budget,
            steps,
            first,
        },
        sender,
    ));
    Ok(Body::from_stream(stream::unfold(
        receiver,
        |mut receiver| async move {
            receiver
                .recv()
                .await
                .map(|frame| (Ok::<_, Infallible>(frame), receiver))
        },
    )))
}

struct ChatStart {
    catalog: Arc<ExternalSearchService>,
    system: String,
    history: Vec<Value>,
    budget: RequestBudget,
    steps: StepBudget,
    first: Prepared,
}

async fn stream_chat(
    db: PgPool,
    client: ChatClient,
    user: Uuid,
    id: Uuid,
    start: ChatStart,
    sender: mpsc::Sender<Bytes>,
) {
    if send(&sender, frame("conversation_id", &id.to_string()))
        .await
        .is_err()
    {
        return;
    }
    let mut collected = String::new();
    let mut cards = Cards::default();
    let turn = Agent {
        cards: &mut cards,
        db: &db,
        user,
        sender: &sender,
        collected: &mut collected,
    };
    let result = tokio::select! {
        biased;
        // Uvicorn cancela el generador y el await del finally no llega a confirmar el texto.
        () = sender.closed() => return,
        result = turn.run(client, start) => result,
    };
    let terminal = match result {
        Ok(ChatEnd::Done) => Bytes::from_static(b"data: [DONE]\n\n"),
        Ok(ChatEnd::Paused) => Bytes::from(format!(
            "data: {}\n\n",
            json!({"error":ai_quota::PAUSED,"code":"glyphai_paused"})
        )),
        Ok(ChatEnd::DailyCap) => frame("error", ai_quota::DAILY_CAPPED),
        Ok(ChatEnd::Saturated) => {
            eprintln!("GlyphAI: {}", LlmError::BedrockSaturated);
            frame("error", SATURATED)
        }
        Err(error) => {
            eprintln!("GlyphAI: {error}");
            frame("error", STREAM_ERROR)
        }
    };
    if !cards.proposals.is_empty() || !cards.listings.is_empty() || !cards.candidates.is_empty() {
        finish_with_cards(&db, id, collected, &cards, &sender, terminal).await;
        return;
    }
    if send(&sender, terminal).await.is_ok()
        && !collected.is_empty()
        && let Err(error) =
            conversation_repository::add_message(&db, id, "assistant", &collected, None).await
    {
        eprintln!("GlyphAI: no se pudo guardar la respuesta de la conversación {id}: {error}");
    }
}

#[derive(Default)]
struct Cards {
    proposals: Vec<Proposal>,
    listings: Vec<ListingQuery>,
    candidates: Vec<ListingItem>,
}

/// Guarda el mensaje antes de enseñar las propuestas: si el usuario confirma al momento,
/// ya tienen que estar en la base de datos.
async fn finish_with_cards(
    db: &PgPool,
    id: Uuid,
    mut collected: String,
    cards: &Cards,
    sender: &mpsc::Sender<Bytes>,
    terminal: Bytes,
) {
    let Cards {
        proposals,
        listings,
        candidates,
    } = cards;
    let mut frames = Vec::new();
    if collected.trim().is_empty() {
        let text = if !proposals.is_empty() {
            PROPOSALS_TEXT
        } else if !candidates.is_empty() {
            "¿Es alguna de estas obras?"
        } else if listings
            .iter()
            .any(|q| q.source == ListingSource::Collection)
        {
            "Aquí tienes los resultados."
        } else {
            "Aquí tienes los resultados del catálogo."
        };
        collected.push_str(text);
        frames.push(frame("delta", text));
    }
    let mut data = json!({});
    for (key, values) in [
        ("proposals", json!(proposals)),
        ("listings", json!(listings)),
        ("candidates", json!(candidates)),
    ] {
        if values.as_array().is_some_and(|v| !v.is_empty()) {
            frames.push(Bytes::from(format!("data: {}\n\n", json!({key:values}))));
            data[key] = values;
        }
    }
    frames.push(terminal);
    if let Err(error) =
        conversation_repository::add_message(db, id, "assistant", &collected, Some(data)).await
    {
        eprintln!("GlyphAI: no se pudieron guardar las tarjetas de la conversación {id}: {error}");
        frames = vec![frame("error", STREAM_ERROR)];
    }
    for frame in frames {
        if send(sender, frame).await.is_err() {
            return;
        }
    }
}

struct Agent<'a> {
    db: &'a PgPool,
    user: Uuid,
    sender: &'a mpsc::Sender<Bytes>,
    collected: &'a mut String,
    cards: &'a mut Cards,
}

enum ChatEnd {
    Done,
    Paused,
    DailyCap,
    Saturated,
}

impl Agent<'_> {
    async fn run(mut self, client: ChatClient, start: ChatStart) -> Result<ChatEnd, String> {
        let client = client
            .get_or_init(ChatBedrock::from_env)
            .await
            .as_ref()
            .map_err(ToString::to_string)?;
        let ChatStart {
            catalog,
            system,
            mut history,
            budget: mut spend,
            steps: mut budget,
            first,
        } = start;
        let mut prepared = Some(first);
        while budget.take() {
            let call = match prepared.take() {
                Some(call) => call,
                None => match client
                    .prepare(&mut spend, &system, &history, &glyphai_tools::DEFINITIONS)
                    .await
                {
                    Ok(call) => call,
                    Err(ApiError::GlyphAiPaused) => return Ok(ChatEnd::Paused),
                    Err(ApiError::GlyphAiDailyCap) => return Ok(ChatEnd::DailyCap),
                    Err(error) => return Err(format!("Falló la reserva de gasto: {error:?}")),
                },
            };
            let mut turn = match client.invoke(call).await {
                Ok(turn) => turn,
                Err(LlmError::BedrockSaturated) => return Ok(ChatEnd::Saturated),
                Err(error) => return Err(error.to_string()),
            };
            let mut first = true;
            loop {
                let text = match turn.next_delta().await {
                    Ok(Some(text)) => text,
                    Ok(None) => break,
                    Err(LlmError::BedrockSaturated) => return Ok(ChatEnd::Saturated),
                    Err(error) => return Err(error.to_string()),
                };
                // Cada turno tras una herramienta empieza en un párrafo nuevo: sin esto el
                // texto de los pasos sale pegado («…primero:Ahora actualizo…»).
                if first && needs_break(self.collected, &text) {
                    self.delta("\n\n").await?;
                }
                first = false;
                self.delta(&text).await?;
            }
            let (content, calls) = turn.finish();
            if calls.is_empty() {
                return Ok(ChatEnd::Done);
            }
            if !budget.take() {
                break;
            }
            history.push(json!({"role": "assistant", "content": content}));
            let catalog = &catalog;
            let mut remaining = 5 - self.cards.listings.len();
            let mut pending = calls
                .into_iter()
                .enumerate()
                .map(|(index, call)| {
                    let listing = matches!(call.name.as_str(), "list_catalog" | "list_collection");
                    let allowed = remaining > 0;
                    if listing && allowed {
                        remaining -= 1
                    }
                    async move {
                        if listing {
                            let (text, query) = if allowed {
                                crate::listing_tool::execute(catalog, self.db, self.user, &call)
                                    .await
                            } else {
                                ("Máximo de cinco listados por mensaje.".into(), None)
                            };
                            (
                                index,
                                Ok((glyphai_tools::result(&call, text), None)),
                                query,
                                vec![],
                            )
                        } else if call.name == "find_work" {
                            let (text, items) = listing_service::find_work(
                                catalog,
                                self.db,
                                self.user,
                                &call.input,
                            )
                            .await
                            .unwrap_or_else(|_| {
                                ("No se ha podido consultar la colección.".into(), vec![])
                            });
                            (
                                index,
                                Ok((glyphai_tools::result(&call, text), None)),
                                None,
                                items,
                            )
                        } else {
                            (
                                index,
                                glyphai_tools::execute(self.db, self.user, call).await,
                                None,
                                vec![],
                            )
                        }
                    }
                })
                .collect::<FuturesUnordered<_>>();
            let mut results = Vec::with_capacity(pending.len());
            while let Some((index, result, query, items)) = pending.next().await {
                let (result, proposal) =
                    result.map_err(|error| format!("Falló la herramienta: {error:?}"))?;
                let text = result["content"]
                    .as_str()
                    .ok_or("Resultado de herramienta sin texto")?;
                send(self.sender, frame("tool", text)).await?;
                results.push((index, result, proposal, query, items));
            }
            // ToolNode emite al terminar cada tool, pero agrega al historial en orden de llamada.
            results.sort_unstable_by_key(|(index, ..)| *index);
            let results = results
                .into_iter()
                .map(|(_, result, proposal, query, items)| {
                    if !items.is_empty() {
                        self.cards.candidates = items;
                    }
                    if let Some(q) = query
                        && !self.cards.listings.contains(&q)
                    {
                        self.cards.listings.push(q)
                    }
                    if let Some(proposal) = proposal
                        && !self
                            .cards
                            .proposals
                            .iter()
                            .any(|other| other.repeats(&proposal))
                    {
                        self.cards.proposals.push(proposal);
                    }
                    result
                })
                .collect::<Vec<_>>();
            history.push(json!({"role": "user", "content": results}));
        }
        if needs_break(self.collected, LIMIT_TEXT) {
            self.delta("\n\n").await?;
        }
        self.delta(LIMIT_TEXT).await?;
        Ok(ChatEnd::Done)
    }

    async fn delta(&mut self, text: &str) -> Result<(), String> {
        self.collected.push_str(text);
        send(self.sender, frame("delta", text)).await
    }
}

fn needs_break(collected: &str, next: &str) -> bool {
    !collected.is_empty() && !collected.ends_with('\n') && !next.starts_with('\n')
}

struct StepBudget(usize);

impl StepBudget {
    fn from_env() -> Result<Self, String> {
        match env::var("LANGGRAPH_DEFAULT_RECURSION_LIMIT") {
            Err(env::VarError::NotPresent) => Ok(Self(RECURSION_LIMIT)),
            Ok(value) => value
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                // La variable puede bajar el tope, nunca subirlo.
                .map(|n| Self(n.min(RECURSION_LIMIT)))
                .ok_or_else(|| {
                    "LANGGRAPH_DEFAULT_RECURSION_LIMIT debe ser un entero positivo".into()
                }),
            Err(error) => Err(format!(
                "No se pudo leer LANGGRAPH_DEFAULT_RECURSION_LIMIT: {error}"
            )),
        }
    }

    fn take(&mut self) -> bool {
        if self.0 == 0 {
            return false;
        }
        self.0 -= 1;
        true
    }
}

fn frame(key: &str, value: &str) -> Bytes {
    Bytes::from(format!(
        "data: {{\"{key}\": {}}}\n\n",
        Value::String(value.into())
    ))
}

async fn send(sender: &mpsc::Sender<Bytes>, frame: Bytes) -> Result<(), String> {
    sender
        .send(frame)
        .await
        .map_err(|_| "El cliente cerró la conexión de chat".into())
}

#[derive(Serialize)]
pub(crate) struct WithConversation<T> {
    conversation_id: Uuid,
    #[serde(flatten)]
    response: T,
}

pub(crate) async fn recommendations(
    db: &PgPool,
    llm: &JsonLlm,
    catalog: &ExternalSearchService,
    user: Uuid,
    id: Option<Uuid>,
    kind: entry_repository::EntryType,
) -> Result<WithConversation<recommendation_service::Response>, ApiError> {
    let trigger = format!("Recomiéndame {}", kind.as_str());
    if let Some(id) = id {
        conversation_service::find(db, user, id).await?;
    }
    let response = recommendation_service::generate(
        db,
        llm,
        catalog,
        user,
        recommendation_service::Request::for_chat(kind),
    )
    .await
    .map_err(|error| match error {
        ApiError::Provider(StatusCode::BAD_GATEWAY, ref detail)
            if detail == recommendation_service::UNEXPECTED =>
        {
            ApiError::Provider(
                StatusCode::BAD_GATEWAY,
                "El proveedor de IA devolvió una respuesta inesperada. Inténtalo de nuevo.".into(),
            )
        }
        other => other,
    })?;
    let conversation_id = conversation_service::resolve(db, user, id, &trigger).await?;
    if id.is_none() {
        conversation_repository::add_message(db, conversation_id, "user", &trigger, None).await?;
    }
    persist_payload(
        db,
        conversation_id,
        &response.chat_text(kind),
        "recommendations",
        &response.recommendations,
    )
    .await?;
    Ok(WithConversation {
        conversation_id,
        response,
    })
}

pub(crate) async fn youtube(
    db: &PgPool,
    client: YoutubeClient,
    llm: &JsonLlm,
    user: Uuid,
    id: Option<Uuid>,
    channels: Vec<String>,
) -> Result<WithConversation<youtube_service::Response>, ApiError> {
    let trigger = format!(
        "Descubre contenido de estos canales:\n{}",
        channels.join("\n")
    );
    if let Some(id) = id {
        conversation_service::find(db, user, id).await?;
    }
    let response = youtube_service::analyze(db, client, llm, user, channels)
        .await
        .map_err(|error| match error {
            ApiError::Provider(StatusCode::INTERNAL_SERVER_ERROR, _) => ApiError::Provider(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error al analizar canales de YouTube. Verifica que las URLs sean válidas.".into(),
            ),
            other => other,
        })?;
    let conversation_id = conversation_service::resolve(db, user, id, &trigger).await?;
    conversation_repository::add_message(db, conversation_id, "user", &trigger, None).await?;
    persist_payload(
        db,
        conversation_id,
        &response.chat_text(),
        "suggestions",
        &response.suggestions,
    )
    .await?;
    Ok(WithConversation {
        conversation_id,
        response,
    })
}

async fn persist_payload(
    db: &PgPool,
    id: Uuid,
    text: &str,
    key: &str,
    data: &impl Serialize,
) -> Result<(), ApiError> {
    let value = serde_json::to_value(data).map_err(|error| {
        eprintln!("GlyphAI: no se pudieron serializar los metadatos de {key}: {error}");
        ApiError::Internal
    })?;
    conversation_repository::add_message(db, id, "assistant", text, Some(json!({key: value})))
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{RECURSION_LIMIT, StepBudget, needs_break};

    #[test]
    fn a_message_makes_at_most_ten_model_calls() {
        let mut budget = StepBudget(RECURSION_LIMIT);
        let mut model_calls = 0;
        // Mismo orden que `Agent::run` cuando el modelo pide herramientas en cada turno.
        while budget.take() {
            model_calls += 1;
            if !budget.take() {
                break;
            }
        }
        assert_eq!(model_calls, 10);
    }

    #[test]
    fn turns_after_a_tool_start_a_new_paragraph() {
        assert!(needs_break(
            "Déjame buscarla primero:",
            "Ahora la actualizo"
        ));
        assert!(!needs_break("", "Hola"));
        assert!(!needs_break("Listo.\n", "Además"));
        assert!(!needs_break("Listo.", "\n\nAdemás"));
    }
}
