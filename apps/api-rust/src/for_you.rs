//! Regla de «Para ti» (D-2): tus géneros favoritos cruzados con la temporada actual, sin IA.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::{
    discover_clients::AnimeItem,
    entry_repository::EntryType,
    home_repository::LibraryEntry,
    title_match::{catalog_titles, normalize_title},
};

#[derive(utoipa::ToSchema, Debug, PartialEq, Serialize)]
#[schema(as = ForYouRecommendations)]
pub(crate) struct Recommendations {
    #[schema(value_type = crate::openapi::ForYouStatus)]
    pub(crate) status: &'static str,
    pub(crate) favorite_genres: Vec<String>,
    pub(crate) items: Vec<Recommendation>,
}

#[derive(utoipa::ToSchema, Debug, PartialEq, Serialize)]
#[schema(as = ForYouItem)]
pub(crate) struct Recommendation {
    pub(crate) anime: AnimeItem,
    pub(crate) reason: Reason,
}

#[derive(utoipa::ToSchema, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = ForYouReason)]
pub(crate) enum Reason {
    RatedEntry {
        entry_title: String,
        entry_rating: f64,
        genres: Vec<String>,
    },
    FavoriteGenres {
        genres: Vec<String>,
        score: f64,
    },
}

/// Nota mínima de una entrada «que te gusta».
const LIKED_RATING: f64 = 7.0;
/// Nota mínima de la entrada que se cita en el motivo `rated_entry`.
const REASON_RATING: f64 = 8.0;
const MIN_LIKED: usize = 3;
const FAVORITE_COUNT: usize = 3;
const ITEM_COUNT: usize = 3;
const REASON_GENRES: usize = 2;

/// Entrada con nota ≥ 7 y géneros (sin repetir, en su orden).
struct Liked<'a> {
    entry: &'a LibraryEntry,
    rating: f64,
    genres: Vec<&'a str>,
}

impl Recommendations {
    pub(crate) fn not_enough_data() -> Self {
        Self {
            status: "not_enough_data",
            favorite_genres: Vec::new(),
            items: Vec::new(),
        }
    }
}

/// Paso 1 de la regla: al menos 3 entradas con nota ≥ 7 y géneros.
pub(crate) fn has_enough_data(library: &[LibraryEntry]) -> bool {
    library.iter().filter_map(liked).count() >= MIN_LIKED
}

pub(crate) fn recommend(
    library: &[LibraryEntry],
    popular: &[AnimeItem],
    top_rated: &[AnimeItem],
) -> Recommendations {
    let liked: Vec<Liked> = library.iter().filter_map(liked).collect();
    if liked.len() < MIN_LIKED {
        return Recommendations::not_enough_data();
    }
    let favorites = favorite_genres(&liked);
    let owned = OwnedAnime::new(library);
    let mut seen = HashSet::new();
    let mut candidates: Vec<(usize, &AnimeItem)> = popular
        .iter()
        .chain(top_rated)
        .filter(|anime| seen.insert(anime.id))
        .filter(|anime| anime.score.is_some() && !owned.contains(anime))
        .map(|anime| (shared_favorites(anime, &favorites).len(), anime))
        .filter(|&(shared, _)| shared > 0)
        .collect();
    candidates.sort_by(|(shared_a, a), (shared_b, b)| {
        shared_b
            .cmp(shared_a)
            .then_with(|| score(b).total_cmp(&score(a)))
            .then_with(|| b.popularity.cmp(&a.popularity))
    });
    let items = candidates
        .into_iter()
        .take(ITEM_COUNT)
        .map(|(_, anime)| Recommendation {
            reason: reason(anime, &liked, &favorites),
            anime: anime.clone(),
        })
        .collect();
    Recommendations {
        status: "ok",
        favorite_genres: favorites.into_iter().map(str::to_owned).collect(),
        items,
    }
}

fn liked(entry: &LibraryEntry) -> Option<Liked<'_>> {
    let rating = entry.rating.filter(|rating| *rating >= LIKED_RATING)?;
    let mut genres: Vec<&str> = Vec::new();
    for genre in entry.genres.iter().flat_map(|genres| genres.0.iter()) {
        if !genre.is_empty() && !genres.contains(&genre.as_str()) {
            genres.push(genre);
        }
    }
    (!genres.is_empty()).then_some(Liked {
        entry,
        rating,
        genres,
    })
}

/// Los 3 géneros en más entradas que te gustan; desempate por nota media desc. y nombre asc.
fn favorite_genres<'a>(liked: &[Liked<'a>]) -> Vec<&'a str> {
    let mut tallies: HashMap<&str, (usize, f64)> = HashMap::new();
    for entry in liked {
        for genre in &entry.genres {
            let (count, sum) = tallies.entry(genre).or_default();
            *count += 1;
            *sum += entry.rating;
        }
    }
    let mut ranked: Vec<(&str, usize, f64)> = tallies
        .into_iter()
        .map(|(genre, (count, sum))| (genre, count, sum / count as f64))
        .collect();
    ranked.sort_by(|(name_a, count_a, mean_a), (name_b, count_b, mean_b)| {
        count_b
            .cmp(count_a)
            .then_with(|| mean_b.total_cmp(mean_a))
            .then_with(|| name_a.cmp(name_b))
    });
    ranked
        .into_iter()
        .take(FAVORITE_COUNT)
        .map(|(genre, _, _)| genre)
        .collect()
}

/// Géneros favoritos que tiene el candidato, en el orden de los favoritos.
fn shared_favorites<'a>(anime: &AnimeItem, favorites: &[&'a str]) -> Vec<&'a str> {
    favorites
        .iter()
        .copied()
        .filter(|genre| anime.genres.iter().any(|own| own == genre))
        .collect()
}

fn reason(anime: &AnimeItem, liked: &[Liked], favorites: &[&str]) -> Reason {
    let best = liked
        .iter()
        .filter(|entry| entry.rating >= REASON_RATING)
        .map(|entry| (entry, shared_with_entry(anime, entry)))
        .filter(|(_, shared)| !shared.is_empty())
        .max_by(|(a, shared_a), (b, shared_b)| {
            a.rating
                .total_cmp(&b.rating)
                .then_with(|| shared_a.len().cmp(&shared_b.len()))
                .then_with(|| a.entry.created_at.cmp(&b.entry.created_at))
        });
    match best {
        Some((entry, shared)) => Reason::RatedEntry {
            entry_title: entry.entry.title.clone(),
            entry_rating: entry.rating,
            genres: shared.into_iter().take(REASON_GENRES).collect(),
        },
        None => Reason::FavoriteGenres {
            genres: shared_favorites(anime, favorites)
                .into_iter()
                .take(REASON_GENRES)
                .map(str::to_owned)
                .collect(),
            score: score(anime),
        },
    }
}

/// Géneros del candidato que también tiene la entrada, en el orden del candidato.
fn shared_with_entry(anime: &AnimeItem, entry: &Liked) -> Vec<String> {
    let mut shared: Vec<String> = Vec::new();
    for genre in &anime.genres {
        if entry.genres.contains(&genre.as_str()) && !shared.contains(genre) {
            shared.push(genre.clone());
        }
    }
    shared
}

fn score(anime: &AnimeItem) -> f64 {
    anime.score.unwrap_or_default()
}

/// Anime que ya están en la biblioteca: por id de AniList o por título normalizado.
struct OwnedAnime<'a> {
    ids: HashSet<&'a str>,
    titles: HashSet<String>,
}

impl<'a> OwnedAnime<'a> {
    fn new(library: &'a [LibraryEntry]) -> Self {
        let anime = library
            .iter()
            .filter(|entry| entry.kind == EntryType::Anime);
        Self {
            ids: anime.clone().filter_map(LibraryEntry::catalog_id).collect(),
            // Excluir de más es inofensivo, así que aquí cuentan todos los títulos de anime,
            // también los de entradas con id.
            titles: anime.map(|entry| normalize_title(&entry.title)).collect(),
        }
    }

    fn contains(&self, anime: &AnimeItem) -> bool {
        self.ids.contains(anime.id.to_string().as_str())
            || catalog_titles(
                anime.title_english.as_deref(),
                anime.title_romaji.as_deref(),
            )
            .iter()
            .any(|title| self.titles.contains(title))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};
    use serde_json::json;
    use sqlx::types::Json;

    use super::*;

    fn entry(title: &str, kind: EntryType, rating: Option<f64>, genres: &[&str]) -> LibraryEntry {
        let mut entry = LibraryEntry::sample(title, kind);
        entry.rating = rating;
        entry.genres = Some(Json(genres.iter().map(|g| (*g).to_owned()).collect()));
        entry
    }

    fn rated(title: &str, rating: f64, genres: &[&str]) -> LibraryEntry {
        entry(title, EntryType::Anime, Some(rating), genres)
    }

    fn created(mut entry: LibraryEntry, at: &str) -> LibraryEntry {
        entry.created_at = at.parse::<DateTime<Utc>>().unwrap();
        entry
    }

    fn anime(
        id: i64,
        title: &str,
        score: Option<f64>,
        popularity: i64,
        genres: &[&str],
    ) -> AnimeItem {
        AnimeItem {
            id,
            title: title.into(),
            title_english: Some(title.into()),
            title_romaji: Some(format!("{title} romaji")),
            cover_url: None,
            cover_color: None,
            score,
            popularity,
            episodes: Some(12),
            studio: None,
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            season: None,
            season_year: None,
            status: None,
            next_episode: None,
        }
    }

    fn ids(result: &Recommendations) -> Vec<i64> {
        result.items.iter().map(|item| item.anime.id).collect()
    }

    /// Tres entradas que te gustan con Mystery, Drama y Romance como favoritos.
    fn base_library() -> Vec<LibraryEntry> {
        vec![
            rated("Monster", 9.0, &["Mystery", "Drama", "Psychological"]),
            rated("Nana", 7.0, &["Drama", "Romance"]),
            rated("Kimi ni Todoke", 7.0, &["Romance"]),
        ]
    }

    #[test]
    fn fewer_than_three_liked_entries_is_not_enough_data() {
        let mut library = vec![
            rated("Monster", 9.0, &["Mystery"]),
            rated("Nana", 7.0, &["Drama"]),
            rated("Floja", 6.9, &["Drama"]),
            rated("Sin géneros", 10.0, &[]),
            entry("Sin nota", EntryType::Anime, None, &["Drama"]),
        ];
        let mut no_genres = rated("Géneros nulos", 9.0, &[]);
        no_genres.genres = None;
        library.push(no_genres);
        let popular = [anime(1, "Serie", Some(8.0), 100, &["Drama"])];
        let result = recommend(&library, &popular, &[]);
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            json!({"status": "not_enough_data", "favorite_genres": [], "items": []})
        );
    }

    #[test]
    fn liked_entries_of_any_type_count() {
        let library = [
            entry("Berserk", EntryType::Manga, Some(9.0), &["Action"]),
            entry("Elden Ring", EntryType::Game, Some(10.0), &["Action"]),
            rated("Frieren", 8.0, &["Fantasy"]),
        ];
        let result = recommend(&library, &[], &[]);
        assert_eq!(result.status, "ok");
        assert_eq!(result.favorite_genres, ["Action", "Fantasy"]);
        assert!(result.items.is_empty());
    }

    #[test]
    fn favorite_genres_break_ties_by_average_rating_then_name() {
        let library = [
            rated("A", 9.0, &["Mystery", "Drama", "Drama"]),
            rated("B", 8.0, &["Drama", "Romance"]),
            rated("C", 7.0, &["Romance", "Sports"]),
            rated("D", 10.0, &["Mystery", "Comedy"]),
            rated("E", 7.0, &["Sports"]),
        ];
        // Mystery 2 (media 9,5), Drama 2 (8,5), Romance 2 (7,5), Sports 2 (7), Comedy 1.
        let result = recommend(&library, &[], &[]);
        assert_eq!(result.favorite_genres, ["Mystery", "Drama", "Romance"]);

        let tied = [
            rated("X", 8.0, &["Sports", "Action"]),
            rated("Y", 8.0, &["Sports", "Action"]),
            rated("Z", 8.0, &["Sports", "Action", "Music"]),
        ];
        assert_eq!(
            recommend(&tied, &[], &[]).favorite_genres,
            ["Action", "Sports", "Music"]
        );
    }

    #[test]
    fn excludes_library_by_id_and_title_unscored_and_unrelated_candidates() {
        let mut library = base_library();
        library.push(rated("Título que no coincide", 5.0, &[]).with_external("anilist", "2"));
        library.push(entry(
            "  CANDIDATA TRES romaji ",
            EntryType::Anime,
            None,
            &[],
        ));
        // Un manga con el mismo título no excluye al anime (EC-16).
        library.push(entry("Candidata Cuatro", EntryType::Manga, None, &[]));
        // Un id de AniList guardado en un manga tampoco.
        library.push(entry("Otro", EntryType::Manga, None, &[]).with_external("anilist", "5"));
        let popular = [
            anime(1, "Sin nota", None, 900, &["Drama"]),
            anime(2, "Ya la tengo por id", Some(9.0), 800, &["Drama"]),
            anime(3, "Candidata Tres", Some(8.0), 700, &["Drama"]),
            anime(4, "Candidata Cuatro", Some(7.0), 600, &["Drama"]),
            anime(5, "Candidata Cinco", Some(7.5), 500, &["Romance"]),
            anime(
                6,
                "Sin género favorito",
                Some(9.9),
                400,
                &["Sports", "Comedy"],
            ),
        ];
        let result = recommend(&library, &popular, &[]);
        assert_eq!(ids(&result), [5, 4]);
    }

    #[test]
    fn orders_by_shared_favorites_score_and_popularity_and_keeps_three() {
        let popular = [
            anime(1, "Uno", Some(9.5), 100, &["Romance"]),
            anime(2, "Dos", Some(8.0), 100, &["Mystery", "Drama"]),
            anime(3, "Tres", Some(8.0), 300, &["Drama", "Romance"]),
            anime(
                4,
                "Cuatro",
                Some(7.0),
                900,
                &["Mystery", "Drama", "Romance"],
            ),
        ];
        // Repetida en las dos listas: cuenta una vez.
        let top_rated = [
            anime(
                4,
                "Cuatro",
                Some(7.0),
                900,
                &["Mystery", "Drama", "Romance"],
            ),
            anime(5, "Cinco", Some(9.9), 9000, &["Mystery"]),
        ];
        let result = recommend(&base_library(), &popular, &top_rated);
        assert_eq!(result.favorite_genres, ["Drama", "Romance", "Mystery"]);
        assert_eq!(ids(&result), [4, 3, 2]);
    }

    #[test]
    fn rated_entry_reason_picks_the_best_matching_entry() {
        let library = [
            created(
                rated("Antigua", 9.0, &["Mystery", "Drama"]),
                "2025-01-01T00:00:00Z",
            ),
            created(
                rated("Reciente", 9.0, &["Mystery", "Drama"]),
                "2026-06-01T00:00:00Z",
            ),
            rated("Un género", 9.0, &["Mystery"]),
            rated("Mejor nota de otro género", 10.0, &["Sports"]),
            rated("Romance", 7.0, &["Romance"]),
        ];
        let popular = [anime(
            1,
            "Candidata",
            Some(8.5),
            100,
            &["Drama", "Mystery", "Thriller"],
        )];
        let result = recommend(&library, &popular, &[]);
        assert_eq!(
            serde_json::to_value(&result.items[0].reason).unwrap(),
            json!({
                "kind": "rated_entry",
                "entry_title": "Reciente",
                "entry_rating": 9.0,
                "genres": ["Drama", "Mystery"]
            })
        );

        // A igual nota, gana la que comparte más géneros aunque sea más antigua.
        let library = [
            created(
                rated("Dos géneros", 9.0, &["Drama", "Mystery"]),
                "2025-01-01T00:00:00Z",
            ),
            created(rated("Un género", 9.0, &["Drama"]), "2026-06-01T00:00:00Z"),
            rated("Otra", 7.0, &["Romance"]),
        ];
        let result = recommend(&library, &popular, &[]);
        assert!(matches!(
            &result.items[0].reason,
            Reason::RatedEntry { entry_title, .. } if entry_title == "Dos géneros"
        ));
    }

    #[test]
    fn favorite_genres_reason_without_an_entry_rated_eight_or_more() {
        let library = [
            rated("A", 7.5, &["Romance", "Drama"]),
            rated("B", 7.0, &["Romance", "Drama"]),
            rated("C", 7.0, &["Mystery"]),
            rated("E", 7.0, &["Mystery"]),
            // Nota 8 pero sin géneros en común con la candidata.
            rated("D", 8.0, &["Sports"]),
        ];
        let popular = [anime(
            1,
            "Candidata",
            Some(8.5),
            100,
            &["Mystery", "Drama", "Romance"],
        )];
        let result = recommend(&library, &popular, &[]);
        assert_eq!(result.favorite_genres, ["Drama", "Romance", "Mystery"]);
        assert_eq!(
            serde_json::to_value(&result.items[0].reason).unwrap(),
            json!({"kind": "favorite_genres", "genres": ["Drama", "Romance"], "score": 8.5})
        );
    }
}
