//! Datos que se comparten entre cuentas. La identidad pública es siempre el nombre de usuario.
use crate::{entry_repository::EntryType, progress::ProgressUnit};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(ToSchema, Serialize, Deserialize, sqlx::Type, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(crate) enum ActivityVisibility {
    Friends,
    Members,
    Nobody,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct Person {
    pub username: String,
    pub avatar_url: String,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct CommentPage {
    #[schema(required)]
    pub own: Option<Comment>,
    pub comments: Vec<Comment>,
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    pub total_pages: i64,
    #[schema(required)]
    pub blocker: Option<CommentBlocker>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct Comment {
    pub id: Uuid,
    pub author: Person,
    pub recommended: bool,
    pub text: String,
    #[schema(required)]
    pub progress: Option<f64>,
    #[schema(required)]
    pub progress_unit: Option<ProgressUnit>,
    pub created_at: DateTime<Utc>,
    #[schema(required)]
    pub edited_at: Option<DateTime<Utc>>,
}

#[derive(ToSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BlockerReason {
    Suspended,
    Progress,
    Email,
    Username,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct CommentBlocker {
    pub reason: BlockerReason,
    #[schema(required)]
    pub minimum: Option<f64>,
    #[schema(required)]
    pub missing: Option<f64>,
    #[schema(required)]
    pub unit: Option<ProgressUnit>,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct CommentWrite {
    pub recommended: bool,
    #[schema(min_length = 1, max_length = 1000)]
    pub text: String,
}

#[derive(ToSchema, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(crate) enum ReportReason {
    Insults,
    Spoiler,
    Spam,
    Other,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct CommentReport {
    pub reason: ReportReason,
}

#[derive(ToSchema, Serialize, Default)]
pub(crate) struct FriendsOverview {
    pub incoming: Vec<IncomingRequest>,
    pub friends: Vec<Friend>,
    pub outgoing: Vec<Person>,
    pub blocked: Vec<Person>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct IncomingRequest {
    #[serde(flatten)]
    pub person: Person,
    pub common_works: i32,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct Friend {
    #[serde(flatten)]
    pub person: Person,
    #[schema(required)]
    pub activity: Option<FriendActivity>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct FriendActivity {
    pub r#type: EntryType,
    pub title: String,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct FriendRequest {
    pub username: String,
}

#[derive(ToSchema, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RequestStatus {
    Requested,
    Friends,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct FriendRequestResult {
    pub status: RequestStatus,
}

#[derive(ToSchema, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProfileRelation {
    #[serde(rename = "self")]
    Myself,
    None,
    Requested,
    Incoming,
    Friends,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct PublicProfile {
    #[serde(flatten)]
    pub person: Person,
    pub relation: ProfileRelation,
    pub activity_visibility: ActivityVisibility,
    pub activity_visible: bool,
    pub favorites: Vec<PublicWork>,
    pub watching: Vec<PublicWork>,
}

#[derive(ToSchema, Serialize, sqlx::FromRow)]
pub(crate) struct PublicWork {
    pub title: String,
    pub r#type: EntryType,
    #[schema(required)]
    pub cover_image: Option<String>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct InboxReport {
    pub id: Uuid,
    pub author: Person,
    /// Cada versión denunciada, lo último primero: el autor pudo editarlo entre medias.
    pub texts: Vec<String>,
    pub reasons: Vec<ReportReason>,
    pub reporters: i64,
    pub work_title: String,
    pub work_type: EntryType,
    #[schema(required)]
    pub entry_id: Option<Uuid>,
    pub comment_exists: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct SuspendedAccount {
    pub user_id: Uuid,
    #[schema(required)]
    pub username: Option<String>,
    pub avatar_url: String,
    pub suspended_at: DateTime<Utc>,
}

#[derive(ToSchema, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ResolutionAction {
    DeleteComment,
    Suspend,
    Dismiss,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct ReportResolution {
    pub action: ResolutionAction,
    /// El `created_at` de la denuncia que se ha leído. Lo que haya llegado después sigue pendiente.
    pub seen_until: DateTime<Utc>,
}

impl Person {
    pub(crate) fn new(id: Uuid, username: String, filename: Option<&str>) -> Self {
        Self {
            username,
            avatar_url: crate::avatar::public_url(id, filename),
        }
    }
}

impl BlockerReason {
    pub(crate) fn forbidden(self) -> crate::error::ApiError {
        crate::error::ApiError::Forbidden(match self {
            Self::Suspended => "Tu cuenta está suspendida.",
            Self::Progress => "Aún no has alcanzado el progreso mínimo para comentar esta obra.",
            Self::Email => "Confirma tu correo para participar.",
            Self::Username => "Elige un nombre de usuario para participar.",
        })
    }
}
