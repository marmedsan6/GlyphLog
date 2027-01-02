//! Esquemas del foro (ADR-049): publicaciones, respuestas, votos y denuncias.
//!
//! Las respuestas de la lista llevan un extracto con los spoilers tapados; el resto del texto
//! viaja tal cual y lo tapa la web.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    collection::query_integer,
    community::{Person, ReportReason},
    entry_repository::EntryType,
    error::ApiError,
};

const SECTIONS: &str = "Input should be 'questions', 'recommendations', 'anime_manga', 'games', 'series_movies' or 'glyphlog'";

#[derive(ToSchema, Serialize, Deserialize, sqlx::Type, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub(crate) enum ForumSection {
    Questions,
    Recommendations,
    AnimeManga,
    Games,
    SeriesMovies,
    Glyphlog,
}

#[derive(ToSchema, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ForumSort {
    Popular,
    Recent,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumOverview {
    pub total: i64,
    pub mine: i64,
    /// Siempre las seis, en el orden de `ForumSection`, con cero si no hay nada.
    pub sections: Vec<ForumSectionCount>,
    /// Obras distintas, primero la publicación más reciente. Como mucho, seis.
    pub works: Vec<ForumTalkedWork>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumSectionCount {
    pub section: ForumSection,
    pub count: i64,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumTalkedWork {
    pub post_id: Uuid,
    pub work: ForumWork,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumWork {
    pub r#type: EntryType,
    #[schema(value_type = crate::entry_repository::ExternalSource)]
    pub external_source: String,
    pub external_id: String,
    pub title: String,
    #[schema(required)]
    pub cover_image: Option<String>,
    /// La entrada de quien mira para esa misma obra, si la tiene.
    #[schema(required)]
    pub entry_id: Option<Uuid>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumPage {
    pub posts: Vec<ForumPostSummary>,
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    pub total_pages: i64,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumPostSummary {
    pub id: Uuid,
    pub author: Person,
    pub own: bool,
    pub section: ForumSection,
    pub title: String,
    pub excerpt: String,
    #[schema(required)]
    pub work: Option<ForumWork>,
    pub votes: i64,
    pub voted: bool,
    pub replies: i64,
    #[schema(required)]
    pub last_reply: Option<ForumLastReply>,
    pub created_at: DateTime<Utc>,
    #[schema(required)]
    pub edited_at: Option<DateTime<Utc>>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumPost {
    pub id: Uuid,
    pub author: Person,
    pub own: bool,
    pub section: ForumSection,
    pub title: String,
    pub text: String,
    #[schema(required)]
    pub work: Option<ForumWork>,
    pub votes: i64,
    pub voted: bool,
    pub replies: i64,
    #[schema(required)]
    pub last_reply: Option<ForumLastReply>,
    pub created_at: DateTime<Utc>,
    #[schema(required)]
    pub edited_at: Option<DateTime<Utc>>,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumLastReply {
    pub username: String,
    pub created_at: DateTime<Utc>,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct ForumPostWrite {
    pub section: ForumSection,
    #[schema(min_length = 1, max_length = 120)]
    pub title: String,
    #[schema(max_length = 4000)]
    pub text: String,
    /// Entrada propia que se enlaza. Sin ella, la publicación va sin obra.
    #[schema(required)]
    pub entry_id: Option<Uuid>,
    /// Al editar, deja la obra que ya había y no mira `entry_id`. Al publicar no hace nada.
    #[serde(default)]
    pub keep_work: bool,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumReplyPage {
    pub replies: Vec<ForumReply>,
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    pub total_pages: i64,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumReply {
    pub id: Uuid,
    pub author: Person,
    pub own: bool,
    /// Si quien responde es el autor de la publicación.
    pub by_post_author: bool,
    pub text: String,
    pub created_at: DateTime<Utc>,
    #[schema(required)]
    pub edited_at: Option<DateTime<Utc>>,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct ForumReplyWrite {
    #[schema(min_length = 1, max_length = 1000)]
    pub text: String,
}

#[derive(ToSchema, Serialize, Deserialize, sqlx::Type, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(crate) enum ForumTarget {
    Post,
    Reply,
}

#[derive(ToSchema, Serialize)]
pub(crate) struct ForumInboxReport {
    /// El id de lo denunciado: la publicación o la respuesta.
    pub id: Uuid,
    pub kind: ForumTarget,
    pub author: Person,
    /// Cada versión denunciada, lo último primero.
    pub texts: Vec<String>,
    pub reasons: Vec<ReportReason>,
    pub reporters: i64,
    pub post_id: Uuid,
    pub post_title: String,
    /// Si la publicación sigue publicada. En una respuesta, la publicación en la que estaba.
    pub post_exists: bool,
    /// Si lo denunciado sigue publicado.
    pub exists: bool,
    /// Las respuestas que tiene la publicación.
    pub replies: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(ToSchema, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ForumResolutionAction {
    Delete,
    Suspend,
    Dismiss,
}

#[derive(ToSchema, Deserialize)]
pub(crate) struct ForumReportResolution {
    pub action: ForumResolutionAction,
    /// El `created_at` de la denuncia que se ha leído. Lo que llegue después sigue pendiente.
    pub seen_until: DateTime<Utc>,
}

/// Lo que pide la lista: `section` y `mine` filtran, `sort` ordena y `page` y `limit` paginan.
pub(crate) struct ForumQuery {
    pub(crate) section: Option<ForumSection>,
    pub(crate) mine: bool,
    pub(crate) sort: ForumSort,
    pub(crate) page: i64,
    pub(crate) limit: i64,
}

impl ForumSection {
    pub(crate) const ALL: [Self; 6] = [
        Self::Questions,
        Self::Recommendations,
        Self::AnimeManga,
        Self::Games,
        Self::SeriesMovies,
        Self::Glyphlog,
    ];
}

impl ForumQuery {
    pub(crate) fn parse(params: &HashMap<String, String>) -> Result<Self, ApiError> {
        let section = params
            .get("section")
            .map(|value| {
                serde_json::from_value::<ForumSection>(serde_json::Value::String(value.clone()))
                    .map_err(|_| ApiError::Invalid(SECTIONS.into()))
            })
            .transpose()?;
        let mine = match params.get("mine").map(String::as_str) {
            None => false,
            Some("true") => true,
            Some("false") => false,
            Some(_) => {
                return Err(ApiError::Invalid("«mine» solo admite true o false.".into()));
            }
        };
        let sort = match params.get("sort").map(String::as_str) {
            None | Some("popular") => ForumSort::Popular,
            Some("recent") => ForumSort::Recent,
            Some(_) => {
                return Err(ApiError::Invalid(
                    "Ordena por «popular» o por «recent».".into(),
                ));
            }
        };
        // Las dos rutas devuelven 422 con el mismo tono que los filtros de la colección.
        let page = query_integer(params, "page", 1).map_err(ApiError::Invalid)?;
        let limit = query_integer(params, "limit", 20).map_err(ApiError::Invalid)?;
        if page < 1 || !(1..=50).contains(&limit) {
            return Err(ApiError::Invalid(
                "La página empieza en 1 y el límite debe estar entre 1 y 50.".into(),
            ));
        }
        Ok(Self {
            section,
            mine,
            sort,
            page,
            limit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_secciones_y_los_ordenes_se_leen_y_se_escriben_igual() {
        let all = ForumSection::ALL.map(|section| serde_json::to_value(section).unwrap());
        assert_eq!(
            all.map(|value| value.as_str().unwrap().to_owned()),
            [
                "questions",
                "recommendations",
                "anime_manga",
                "games",
                "series_movies",
                "glyphlog"
            ]
        );
        assert_eq!(serde_json::to_value(ForumSort::Popular).unwrap(), "popular");
        assert_eq!(serde_json::to_value(ForumTarget::Reply).unwrap(), "reply");
    }

    #[test]
    fn los_filtros_de_la_lista_se_validan() {
        let parse = |pairs: &[(&str, &str)]| {
            let params = pairs
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect();
            ForumQuery::parse(&params)
        };
        let empty = parse(&[]).unwrap();
        assert_eq!(
            (
                empty.section,
                empty.mine,
                empty.sort,
                empty.page,
                empty.limit
            ),
            (None, false, ForumSort::Popular, 1, 20)
        );
        let full = parse(&[
            ("section", "anime_manga"),
            ("mine", "true"),
            ("sort", "recent"),
            ("page", "2"),
            ("limit", "50"),
        ])
        .unwrap();
        assert_eq!(full.section, Some(ForumSection::AnimeManga));
        assert!(full.mine);
        assert_eq!(full.sort, ForumSort::Recent);
        assert_eq!((full.page, full.limit), (2, 50));
        for invalid in [
            &[("section", "general")][..],
            &[("mine", "sí")],
            &[("sort", "viejas")],
            &[("page", "0")],
            &[("limit", "51")],
            &[("limit", "0")],
        ] {
            assert!(
                matches!(parse(invalid), Err(ApiError::Invalid(_))),
                "{invalid:?}"
            );
        }
    }
}
