//! Casos de uso de Favoritas y «Mis listas» (ADR-045). Solo la sesión web los usa.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    entry_repository::{self, EntryListItem},
    error::ApiError,
    list_repository::{self, List, ListContents, ListFilters, ListKind, ListMembership},
};

const FAVORITES: &str = "favorites";
const NAME_MAX_LENGTH: usize = 60;
const GENRE_MAX_LENGTH: usize = 100;
/// Cada lista automática recorre la colección al abrir «Mis listas»: el tope acota esa consulta.
const MAX_LISTS: i64 = 50;
const COVERS: i64 = 4;
const DRAFT_COVERS: i64 = 6;
const ONLY_AUTO_HAS_FILTERS: &str = "Solo llevan filtros las listas que se llenan solas";
const LIST_MISSING: ApiError = ApiError::Missing("Lista no encontrada");

/// `favorites` o el id de una lista propia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListRef {
    Favorites,
    Own(Uuid),
}

impl ListRef {
    pub(crate) fn parse(raw: &str) -> Result<Self, ApiError> {
        if raw == FAVORITES {
            return Ok(Self::Favorites);
        }
        Uuid::parse_str(raw)
            .map(Self::Own)
            .map_err(|_| ApiError::Invalid("El id de la lista no es válido".into()))
    }
}

#[derive(Deserialize, utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum NewListKind {
    Manual,
    Auto,
}

/// Solo una lista `auto` lleva filtros. Sin ninguno, entra toda la colección.
#[derive(Deserialize, utoipa::ToSchema, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListCreate {
    #[schema(min_length = 1, max_length = 60, pattern = r"\S")]
    name: String,
    kind: NewListKind,
    #[schema(nullable = false)]
    filters: Option<ListFilters>,
}

impl ListCreate {
    pub(crate) fn parse(body: Value) -> Result<Self, ApiError> {
        let mut list: Self = from_body(body)?;
        list.name = check_name(&list.name)?;
        if list.kind == NewListKind::Manual && list.filters.is_some() {
            return Err(ApiError::Invalid(ONLY_AUTO_HAS_FILTERS.into()));
        }
        list.filters = list.filters.map(check_filters).transpose()?;
        Ok(list)
    }
}

/// La clase no se cambia: una lista no pasa de llenarse a mano a llenarse sola.
#[derive(Deserialize, utoipa::ToSchema, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListUpdate {
    #[schema(min_length = 1, max_length = 60, pattern = r"\S")]
    name: String,
    /// Solo en las listas `auto`. Sustituyen a los que había; si no llegan, se quedan como están.
    #[schema(nullable = false)]
    filters: Option<ListFilters>,
}

impl ListUpdate {
    pub(crate) fn parse(body: Value) -> Result<Self, ApiError> {
        let mut list: Self = from_body(body)?;
        list.name = check_name(&list.name)?;
        list.filters = list.filters.map(check_filters).transpose()?;
        Ok(list)
    }
}

fn from_body<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, ApiError> {
    serde_json::from_value(body)
        .map_err(|error| ApiError::Invalid(format!("La lista no es válida: {error}")))
}

fn check_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ApiError::Invalid("Ponle un nombre a la lista".into()));
    }
    if name.chars().count() > NAME_MAX_LENGTH {
        return Err(ApiError::Invalid(format!(
            "El nombre de la lista no puede pasar de {NAME_MAX_LENGTH} caracteres"
        )));
    }
    Ok(name.to_owned())
}

pub(crate) fn check_filters(mut filters: ListFilters) -> Result<ListFilters, ApiError> {
    if filters
        .min_rating
        .is_some_and(|rating| !(1..=10).contains(&rating))
    {
        return Err(ApiError::Invalid(
            "La nota mínima va de 1 a 10, sin decimales".into(),
        ));
    }
    filters.genre = filters
        .genre
        .map(|genre| genre.trim().to_owned())
        .filter(|genre| !genre.is_empty());
    if filters
        .genre
        .as_ref()
        .is_some_and(|genre| genre.chars().count() > GENRE_MAX_LENGTH)
    {
        return Err(ApiError::Invalid("El género es demasiado largo".into()));
    }
    Ok(filters)
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ListSummary {
    /// `favorites` o el id de la lista.
    id: String,
    name: String,
    kind: ListKind,
    /// Solo en las listas `auto`.
    #[schema(required)]
    filters: Option<ListFilters>,
    #[serde(flatten)]
    contents: ListContents,
}

impl ListSummary {
    fn new(list: List, contents: ListContents) -> Self {
        Self {
            id: match list.kind {
                ListKind::Favorites => FAVORITES.into(),
                ListKind::Manual | ListKind::Auto => list.id.to_string(),
            },
            name: list.name,
            kind: list.kind,
            filters: (list.kind == ListKind::Auto).then_some(list.filters),
            contents,
        }
    }
}

/// Favoritas primero y después las propias, por orden de creación.
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ListCollection {
    lists: Vec<ListSummary>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ListPage {
    list: ListSummary,
    entries: Vec<EntryListItem>,
    page: i64,
    limit: i64,
    total_pages: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ListGenres {
    genres: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct EntryLists {
    lists: Vec<ListMembership>,
}

pub(crate) async fn all(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<ListCollection, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let favorites = List::favorites(user);
    let contents = list_repository::contents(&mut db, &favorites, COVERS).await?;
    let own = list_repository::all_with_contents(&mut db, user, COVERS).await?;
    Ok(ListCollection {
        lists: std::iter::once(ListSummary::new(favorites, contents))
            .chain(
                own.into_iter()
                    .map(|found| ListSummary::new(found.list, found.contents)),
            )
            .collect(),
    })
}

pub(crate) async fn page(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(ListRef, i64, i64), ApiError>,
) -> Result<ListPage, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let (list, page, limit) = request?;
    if page < 1 {
        return Err(ApiError::Invalid("page debe ser mayor o igual a 1".into()));
    }
    if !(1..=100).contains(&limit) {
        return Err(ApiError::Invalid("limit debe estar entre 1 y 100".into()));
    }
    let offset = (page - 1)
        .checked_mul(limit)
        .ok_or_else(|| ApiError::Invalid("page está fuera de rango".into()))?;
    let list = match list {
        ListRef::Favorites => List::favorites(user),
        ListRef::Own(id) => list_repository::find_owned(&mut db, id, user)
            .await?
            .ok_or(LIST_MISSING)?,
    };
    let entries = list_repository::entries(&mut db, &list, limit, offset).await?;
    let contents = list_repository::contents(&mut db, &list, COVERS).await?;
    let total = contents.total;
    Ok(ListPage {
        list: ListSummary::new(list, contents),
        entries,
        page,
        limit,
        total_pages: total / limit + i64::from(total % limit != 0),
    })
}

pub(crate) async fn create(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<ListCreate, ApiError>,
) -> Result<ListSummary, ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let request = request?;
    if list_repository::count_locked(&mut tx, user).await? >= MAX_LISTS {
        return Err(ApiError::Invalid(format!(
            "Has llegado al máximo de {MAX_LISTS} listas. Borra alguna para crear otra."
        )));
    }
    let list = List {
        id: Uuid::new_v4(),
        user_id: user,
        name: request.name,
        kind: match request.kind {
            NewListKind::Manual => ListKind::Manual,
            NewListKind::Auto => ListKind::Auto,
        },
        filters: request.filters.unwrap_or_default(),
    };
    list_repository::insert(&mut tx, &list).await?;
    let contents = list_repository::contents(&mut tx, &list, COVERS).await?;
    tx.commit().await?;
    Ok(ListSummary::new(list, contents))
}

pub(crate) async fn update(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    list: Result<ListRef, ApiError>,
    request: Result<ListUpdate, ApiError>,
) -> Result<ListSummary, ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let ListRef::Own(id) = list? else {
        return Err(ApiError::Conflict("Favoritas no se puede editar"));
    };
    let request = request?;
    let mut list = list_repository::find_owned(&mut tx, id, user)
        .await?
        .ok_or(LIST_MISSING)?;
    if list.kind == ListKind::Manual && request.filters.is_some() {
        return Err(ApiError::Invalid(ONLY_AUTO_HAS_FILTERS.into()));
    }
    list.name = request.name;
    if let Some(filters) = request.filters {
        list.filters = filters;
    }
    // Otra pestaña pudo borrarla después de leerla.
    if !list_repository::update_owned(&mut tx, &list).await? {
        return Err(LIST_MISSING);
    }
    let contents = list_repository::contents(&mut tx, &list, COVERS).await?;
    tx.commit().await?;
    Ok(ListSummary::new(list, contents))
}

pub(crate) async fn delete(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    list: Result<ListRef, ApiError>,
) -> Result<(), ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let ListRef::Own(id) = list? else {
        return Err(ApiError::Conflict("Favoritas no se puede borrar"));
    };
    if list_repository::delete_owned(&mut db, id, user).await? {
        Ok(())
    } else {
        Err(LIST_MISSING)
    }
}

/// Mete o saca una entrada propia de Favoritas o de una lista que llena la persona.
pub(crate) async fn set_member(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(ListRef, Uuid), ApiError>,
    included: bool,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let (list, entry) = request?;
    match list {
        ListRef::Favorites => {
            if !list_repository::set_favorite(&mut tx, user, entry, included).await? {
                return Err(ApiError::NotFound);
            }
        }
        ListRef::Own(id) => {
            let (kind, owns_entry) = list_repository::hold_pair(&mut tx, user, id, entry)
                .await?
                .ok_or(LIST_MISSING)?;
            if !owns_entry {
                return Err(ApiError::NotFound);
            }
            if kind != ListKind::Manual {
                return Err(ApiError::Conflict(
                    "Esta lista se llena sola con sus filtros: no se le añaden ni se le quitan obras",
                ));
            }
            list_repository::set_member(&mut tx, id, entry, included).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Lo que entraría ahora mismo en una lista con esos filtros.
pub(crate) async fn preview(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    filters: Result<ListFilters, ApiError>,
) -> Result<ListContents, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let draft = List::draft(user, filters?);
    Ok(list_repository::contents(&mut db, &draft, DRAFT_COVERS).await?)
}

pub(crate) async fn genres(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<ListGenres, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let genres = list_repository::genres(&mut db, user).await?;
    Ok(ListGenres { genres })
}

pub(crate) async fn of_entry(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    entry: Result<Uuid, ApiError>,
) -> Result<EntryLists, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let entry = entry?;
    entry_repository::find_owned(&mut db, entry, user)
        .await?
        .ok_or(ApiError::NotFound)?;
    let lists = list_repository::memberships(&mut db, user, entry).await?;
    Ok(EntryLists { lists })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_needs_a_short_name_and_only_auto_lists_have_filters() {
        let parse = |body| ListCreate::parse(body);
        let list = parse(json!({"name": "  Con Laura ", "kind": "manual"})).unwrap();
        assert_eq!(list.name, "Con Laura");
        assert!(parse(json!({"name": "ñ".repeat(60), "kind": "manual"})).is_ok());
        let filters = json!({"type": "series", "min_rating": 9, "genre": "  "});
        let list = parse(json!({"name": "A", "kind": "auto", "filters": filters})).unwrap();
        assert!(list.filters.unwrap().genre.is_none());

        for body in [
            Value::Null,
            json!({"kind": "manual"}),
            json!({"name": "   ", "kind": "manual"}),
            json!({"name": "a".repeat(61), "kind": "manual"}),
            json!({"name": "A", "kind": "favorites"}),
            json!({"name": "A", "kind": "manual", "filters": {}}),
            json!({"name": "A", "kind": "manual", "user_id": Uuid::nil()}),
            json!({"name": "A", "kind": "auto", "filters": {"min_rating": 0}}),
            json!({"name": "A", "kind": "auto", "filters": {"min_rating": 11}}),
            json!({"name": "A", "kind": "auto", "filters": {"min_rating": 8.5}}),
            json!({"name": "A", "kind": "auto", "filters": {"type": "book"}}),
            json!({"name": "A", "kind": "auto", "filters": {"genre": "g".repeat(101)}}),
            json!({"name": "A", "kind": "auto", "filters": {"año": 2020}}),
        ] {
            assert!(
                matches!(parse(body.clone()), Err(ApiError::Invalid(_))),
                "{body}"
            );
        }
    }

    #[test]
    fn an_edit_follows_the_same_rules_and_cannot_change_the_kind() {
        let parse = |body| ListUpdate::parse(body);
        let list = parse(json!({"name": " Verano ", "filters": {"min_rating": 9}})).unwrap();
        assert_eq!(list.name, "Verano");
        assert!(parse(json!({"name": "Verano"})).unwrap().filters.is_none());
        for body in [
            Value::Null,
            json!({"filters": {}}),
            json!({"name": "  "}),
            json!({"name": "a".repeat(61)}),
            json!({"name": "A", "kind": "manual"}),
            json!({"name": "A", "filters": {"min_rating": 11}}),
            json!({"name": "A", "filters": {"genre": "g".repeat(101)}}),
        ] {
            assert!(
                matches!(parse(body.clone()), Err(ApiError::Invalid(_))),
                "{body}"
            );
        }
    }

    #[test]
    fn a_list_reference_is_favorites_or_an_id() {
        assert_eq!(ListRef::parse("favorites").unwrap(), ListRef::Favorites);
        let id = Uuid::new_v4();
        assert_eq!(ListRef::parse(&id.to_string()).unwrap(), ListRef::Own(id));
        assert!(ListRef::parse("Favoritas").is_err());
    }
}
