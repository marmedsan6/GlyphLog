//! Formatos HTTP que no tienen un tipo Rust equivalente antes de validar o serializar.
//! Los tipos de este módulo solo describen el contrato, nunca procesan peticiones.
#![allow(dead_code)]

use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    entry_repository::{EntryStatus, EntryType, ExternalSource, Season},
    progress::ProgressUnit,
    recommendation_service, youtube_service,
};

#[derive(ToSchema)]
pub(crate) struct UserCreate {
    captcha_token: Option<String>,
    #[schema(format = Email)]
    email: String,
    #[schema(min_length = 8, max_length = 128, pattern = r"\S")]
    password: String,
}

#[derive(ToSchema)]
pub(crate) struct GoogleLoginRequest {
    id_token: String,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum DeviceScope {
    Companion,
    Assistant,
}

#[derive(ToSchema)]
pub(crate) enum CatalogSource {
    AniList,
    #[schema(rename = "IGDB")]
    Igdb,
    Trakt,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum ProgressEventType {
    Update,
    Reset,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
pub(crate) enum ForYouStatus {
    Ok,
    NotEnoughData,
}

/// Campos de texto de EntryCreate::parse. La temporada solo se admite para anime.
/// El origen y el identificador externo deben enviarse juntos.
#[derive(ToSchema)]
pub(crate) struct EntryFields {
    #[schema(min_length = 1, max_length = 500, pattern = r"\S")]
    title: String,
    r#type: EntryType,
    status: EntryStatus,
    /// Número entre 1 y 10.
    #[schema(required = false)]
    rating: String,
    /// Entero entre 1950 y 2100.
    #[schema(required = false)]
    year: String,
    #[schema(required = false, max_length = 5000)]
    notes: String,
    #[schema(required = false, max_length = 500)]
    cover_image_url: String,
    #[schema(required = false)]
    progress_unit: ProgressUnit,
    /// Número no negativo.
    #[schema(required = false)]
    progress_total: String,
    #[schema(required = false)]
    season: Season,
    #[schema(required = false)]
    external_source: ExternalSource,
    #[schema(required = false, pattern = "^[0-9]{1,32}$")]
    external_id: String,
}

#[derive(ToSchema)]
pub(crate) struct EntryMultipart {
    #[serde(flatten)]
    fields: EntryFields,
    /// JPG, PNG o WebP de hasta 5 MiB y 4096 píxeles por lado. El formulario admite hasta 12 MiB.
    #[schema(required = false, format = Binary)]
    cover_image: String,
}

#[derive(ToSchema)]
pub(crate) struct CoverUpload {
    /// JPG, PNG o WebP de hasta 5 MiB y 4096 píxeles por lado. El formulario admite hasta 12 MiB.
    #[schema(format = Binary)]
    cover_image: String,
}

#[derive(ToSchema)]
pub(crate) struct AvatarUpload {
    /// JPG, PNG o WebP de hasta 2 MiB.
    #[schema(format = Binary)]
    avatar: String,
}

#[derive(ToSchema)]
pub(crate) struct FeedbackForm {
    #[schema(value_type = crate::feedback_service::FeedbackKind)]
    kind: String,
    #[schema(min_length = 1, max_length = 2000, pattern = r"\S")]
    message: String,
    /// Permiso para escribir al correo de la cuenta.
    #[schema(required = false, default = false)]
    contact_allowed: bool,
    /// Ruta en la que estaba. Como la versión y la captura, solo se guarda con `bug`.
    #[schema(required = false, max_length = 300)]
    page: String,
    #[schema(required = false, max_length = 40)]
    app_version: String,
    /// JPG, PNG o WebP de hasta 5 MiB y 4096 píxeles por lado. Solo con `bug`.
    #[schema(required = false, format = Binary)]
    screenshot: String,
}

#[derive(ToSchema)]
pub(crate) struct ImportExecuteRequest {
    #[schema(max_items = 500)]
    entries: Vec<ParsedEntryInput>,
}

struct Nonnegative;

impl ToSchema for Nonnegative {}
impl utoipa::PartialSchema for Nonnegative {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{ObjectBuilder, Type};
        ObjectBuilder::new()
            .schema_type(Type::Number)
            .minimum(Some(0))
            .into()
    }
}

// import_input::decimal acepta texto y números, pero ParsedEntry siempre emite texto.
#[derive(ToSchema)]
#[serde(untagged)]
enum DecimalInput {
    Number(Nonnegative),
    /// Decimal no negativo. Se admite notación científica.
    Text(String),
}

#[derive(ToSchema)]
struct ParsedEntryInput {
    title: String,
    r#type: EntryType,
    status: EntryStatus,
    #[schema(minimum = 1, maximum = 10)]
    rating: Option<i32>,
    current_progress: Option<DecimalInput>,
    progress_total: Option<DecimalInput>,
    #[schema(minimum = 1900, maximum = 2100)]
    year: Option<i32>,
    #[schema(max_length = 1000)]
    notes: Option<String>,
    #[schema(minimum = 0, maximum = 1)]
    confidence: f64,
    anilist_id: Option<String>,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(ToSchema)]
#[serde(untagged)]
pub(crate) enum ChangeValue {
    Text(String),
    Year(i32),
    Genres(Vec<String>),
}

#[derive(ToSchema)]
#[serde(untagged)]
pub(crate) enum ProposalArgs {
    Create {
        title: String,
        r#type: EntryType,
        status: EntryStatus,
        year: Option<i32>,
        #[serde(flatten)]
        fields: ProposalFields,
    },
    Update {
        entry_id: Uuid,
        status: Option<EntryStatus>,
        #[serde(flatten)]
        fields: ProposalFields,
    },
}

#[derive(ToSchema)]
pub(crate) struct ProposalFields {
    rating: Option<f64>,
    current_progress: Option<f64>,
    progress_total: Option<f64>,
    notes: Option<String>,
    genres: Option<Vec<String>>,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum Opinion {
    Positive,
    Mixed,
    Negative,
}

#[derive(ToSchema)]
pub(crate) struct YoutubeAnalysisRequest {
    #[schema(min_items = 1, max_items = 5)]
    channel_urls: Vec<String>,
}

#[derive(ToSchema)]
pub(crate) struct GenerateChatYoutubeRequest {
    conversation_id: Option<Uuid>,
    #[serde(flatten)]
    request: YoutubeAnalysisRequest,
}

#[derive(ToSchema)]
pub(crate) struct GenerateChatRecommendationsRequest {
    conversation_id: Option<Uuid>,
    r#type: EntryType,
}

// Especializaciones de WithConversation<T> con nombres estables para los clientes.
#[derive(ToSchema)]
pub(crate) struct GenerateChatRecommendationsResponse {
    conversation_id: Uuid,
    #[serde(flatten)]
    response: recommendation_service::Response,
}

#[derive(ToSchema)]
pub(crate) struct GenerateChatYoutubeResponse {
    conversation_id: Uuid,
    #[serde(flatten)]
    response: youtube_service::Response,
}

#[derive(ToSchema)]
pub(crate) struct AiUnavailable {
    detail: String,
    /// Solo se incluye cuando se ha agotado el presupuesto global.
    #[schema(required = false)]
    code: PauseCode,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
enum PauseCode {
    GlyphaiPaused,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct HistoryQuery {
    #[param(required = false, default = 20, minimum = 1, maximum = 100)]
    limit: i64,
    #[param(nullable = false)]
    cursor: Option<String>,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ConversationQuery {
    #[param(required = false, default = 1, minimum = 1)]
    page: i64,
    #[param(required = false, default = 15, minimum = 1, maximum = 50)]
    limit: i64,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct AnimeQuery {
    #[param(required = false, default = "current")]
    period: crate::discover_service::SeasonPeriod,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MangaQuery {
    #[param(required = false, default = "trending")]
    list: crate::discover_clients::MangaList,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum ScreenType {
    Series,
    Movie,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ReleasesQuery {
    r#type: ScreenType,
    /// Este mes o el que viene.
    #[param(required = false, default = "current")]
    period: crate::discover_service::SeasonPeriod,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct GamesQuery {
    #[param(required = false, default = "month")]
    window: crate::season::GameWindow,
}
