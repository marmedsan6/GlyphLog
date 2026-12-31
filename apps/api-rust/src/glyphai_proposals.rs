//! Cambios que GlyphAI propone y que solo se guardan cuando el usuario los confirma.
//!
//! El modelo lee datos que no controla el usuario (notas o títulos copiados de otro sitio),
//! así que una orden escondida en ellos puede hacerle llamar a una herramienta. Por eso sus
//! herramientas nunca escriben: dejan aquí una propuesta y el clic del usuario la aplica.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{conversation_repository, entry_repository::Entry, error::ApiError, glyphai_tools};

#[derive(utoipa::ToSchema, Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[schema(as = ProposalAction)]
pub(crate) enum Action {
    Create,
    Update,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[schema(as = ProposalStatus)]
enum Status {
    Pending,
    Saved,
    Discarded,
}

#[derive(utoipa::ToSchema, Debug, Deserialize, Serialize)]
#[schema(as = ChatProposal)]
pub(crate) struct Proposal {
    id: Uuid,
    action: Action,
    status: Status,
    title: String,
    #[schema(value_type = crate::entry_repository::EntryType)]
    r#type: String,
    changes: Vec<Change>,
    /// Argumentos ya validados. Al confirmar se usan estos, no los que mande el cliente.
    #[schema(value_type = crate::openapi::ProposalArgs)]
    args: Value,
}

#[derive(utoipa::ToSchema, Debug, Deserialize, PartialEq, Serialize)]
#[schema(as = ProposalChange)]
struct Change {
    field: String,
    #[schema(value_type = Option<crate::openapi::ChangeValue>, required)]
    before: Value,
    #[schema(value_type = Option<crate::openapi::ChangeValue>, required)]
    after: Value,
}

impl Proposal {
    /// `before` es la entrada actual (nada si se crea) y `after`, cómo quedaría.
    pub(crate) fn new(action: Action, before: Option<&Entry>, after: &Entry, args: Value) -> Self {
        Self {
            id: Uuid::new_v4(),
            action,
            status: Status::Pending,
            title: after.title.clone(),
            r#type: after.r#type.as_str().into(),
            changes: diff(before.map(fields).as_ref(), &fields(after)),
            args,
        }
    }

    /// El modelo a veces repite la misma llamada en un turno.
    pub(crate) fn repeats(&self, other: &Self) -> bool {
        self.action == other.action && self.args == other.args
    }

    pub(crate) fn changes_nothing(&self) -> bool {
        self.changes.is_empty()
    }
}

/// Campos que las herramientas del chat pueden cambiar, en el orden en que se muestran.
fn fields(entry: &Entry) -> [(&'static str, Value); 7] {
    let number =
        |value: Option<rust_decimal::Decimal>| json!(value.map(|n| n.normalize().to_string()));
    [
        ("status", json!(entry.status.as_str())),
        ("rating", number(entry.rating)),
        ("current_progress", number(entry.current_progress)),
        ("progress_total", number(entry.progress_total)),
        ("year", json!(entry.year)),
        (
            "genres",
            json!(entry.genres.as_ref().map(|genres| &genres.0)),
        ),
        ("notes", json!(entry.notes)),
    ]
}

fn diff<const N: usize>(
    before: Option<&[(&'static str, Value); N]>,
    after: &[(&'static str, Value); N],
) -> Vec<Change> {
    after
        .iter()
        .enumerate()
        .map(|(index, (field, after))| Change {
            field: (*field).into(),
            before: before.map_or(Value::Null, |before| before[index].1.clone()),
            after: after.clone(),
        })
        .filter(|change| change.before != change.after)
        .collect()
}

/// Guarda o descarta una propuesta pendiente. El cambio en la colección y el nuevo estado
/// van en la misma transacción: un doble clic no la aplica dos veces y, si falla, sigue
/// pendiente.
pub(crate) async fn decide(
    db: &PgPool,
    user: Uuid,
    conversation: Uuid,
    id: Uuid,
    save: bool,
) -> Result<Proposal, ApiError> {
    const MISSING: ApiError = ApiError::Missing("Propuesta no encontrada");
    let mut tx = db.begin().await?;
    // Al guardar se escribe en la colección con el mensaje todavía bloqueado.
    if save && !crate::session_repository::hold_user(&mut tx, user).await? {
        return Err(MISSING);
    }
    let (message, mut metadata) =
        conversation_repository::lock_proposal(&mut tx, user, conversation, id)
            .await?
            .ok_or(MISSING)?;
    let stored = metadata["proposals"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .find(|item| item["id"] == json!(id))
        .ok_or(MISSING)?;
    let mut proposal = Proposal::deserialize(&*stored).map_err(|error| {
        eprintln!("GlyphAI: propuesta {id} ilegible: {error}");
        ApiError::Internal
    })?;
    if proposal.status != Status::Pending {
        return Err(ApiError::Conflict(
            "Esta propuesta ya se guardó o se descartó. Recarga la conversación.",
        ));
    }
    if save {
        let (before, after) =
            glyphai_tools::apply(&mut tx, user, proposal.action, &proposal.args).await?;
        // Se guarda lo que enseñaba la tarjeta o nada: la entrada pudo cambiar después.
        if diff(before.as_ref().map(fields).as_ref(), &fields(&after)) != proposal.changes {
            return Err(ApiError::Conflict(
                "La entrada ha cambiado desde que GlyphAI preparó esta propuesta. Descártala y pídesela otra vez.",
            ));
        }
    }
    proposal.status = if save {
        Status::Saved
    } else {
        Status::Discarded
    };
    stored["status"] = json!(proposal.status);
    conversation_repository::set_metadata(&mut tx, message, metadata).await?;
    tx.commit().await?;
    Ok(proposal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shows_the_fields_that_change() {
        let before = [("status", json!("on_hold")), ("rating", json!("10"))];
        let after = [("status", json!("on_hold")), ("rating", json!("1"))];
        assert_eq!(
            diff(Some(&before), &after),
            [Change {
                field: "rating".into(),
                before: json!("10"),
                after: json!("1"),
            }]
        );
    }

    #[test]
    fn a_new_entry_only_lists_the_fields_with_data() {
        let after = [("status", json!("completed")), ("notes", Value::Null)];
        assert_eq!(
            diff(None, &after),
            [Change {
                field: "status".into(),
                before: Value::Null,
                after: json!("completed"),
            }]
        );
    }

    #[test]
    fn stored_proposals_keep_their_shape() {
        let stored = json!({
            "id": "5b640860-8790-4493-9f65-29c0200835f7", "action": "update",
            "status": "pending", "title": "Berserk", "type": "manga",
            "changes": [{"field": "rating", "before": "10", "after": "1"}],
            "args": {"entry_id": "01c9e19e-06dc-4715-b764-0e14cca0805d", "rating": 1.0}
        });
        let proposal = Proposal::deserialize(&stored).unwrap();
        assert_eq!(proposal.status, Status::Pending);
        assert_eq!(serde_json::to_value(proposal).unwrap(), stored);
    }
}
