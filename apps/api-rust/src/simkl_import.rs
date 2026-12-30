use super::*;
use crate::{
    catalog_clients::SearchResult, entry_repository::ReleaseStatus, title_match::normalize_title,
    trakt_client::ScreenIds,
};
use futures_util::{StreamExt, stream};
use tokio::time::{Instant, timeout_at};

/// Las listas de Simkl: cómo se piden y con qué nombre dicen si han cambiado.
const LISTS: [(EntryType, &str, &str); 3] = [
    (EntryType::Anime, "anime", "anime"),
    (EntryType::Series, "shows", "tv_shows"),
    (EntryType::Movie, "movies", "movies"),
];
/// Obras que se buscan en Trakt cada cinco minutos, entre todas las personas. Son dos o tres
/// peticiones cada una, y Trakt admite mil en ese tiempo para toda la aplicación.
const LOOKUPS: usize = 300;
const LOOKUP_WINDOW: Duration = Duration::from_secs(300);
/// Hasta cuándo se busca, desde que se pide la vista previa: nginx corta al minuto.
const LOOKUP_DEADLINE: Duration = Duration::from_secs(35);

/// Búsquedas gastadas desde el principio de la ventana en curso.
#[derive(Default)]
pub(super) struct Lookups(std::sync::Mutex<Option<(Instant, usize)>>);
impl Lookups {
    /// Reserva las que queden, hasta `wanted`.
    pub(super) fn take(&self, now: Instant, wanted: usize) -> usize {
        let mut window = self.0.lock().expect("lock de búsquedas");
        let (start, used) = window
            .filter(|(start, _)| now - *start < LOOKUP_WINDOW)
            .unwrap_or((now, 0));
        let granted = wanted.min(LOOKUPS - used);
        *window = Some((start, used + granted));
        granted
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, ToSchema, sqlx::FromRow)]
pub(crate) struct SimklState {
    pub(crate) status: EntryStatus,
    #[schema(required)]
    pub(crate) progress: Option<i32>,
    #[schema(required)]
    pub(crate) rating: Option<f64>,
}
/// Las vistas previas guardadas por la versión anterior solo traían anime.
fn anime() -> EntryType {
    EntryType::Anime
}
#[derive(Serialize, Deserialize, Clone, ToSchema)]
pub(crate) struct SimklItem {
    #[serde(default = "anime")]
    #[schema(required)]
    pub(crate) r#type: EntryType,
    pub(crate) external_id: String,
    pub(crate) title: String,
    #[schema(required)]
    pub(crate) year: Option<i32>,
    pub(crate) state: SimklState,
}
#[derive(Serialize, ToSchema)]
struct SimklConflict {
    r#type: EntryType,
    external_id: String,
    entry_id: Uuid,
    title: String,
    glyphlog: SimklState,
    simkl: SimklState,
}
#[derive(Serialize, ToSchema)]
struct SimklSkipped {
    title: String,
    reason: String,
}
#[derive(Default, Serialize, ToSchema)]
pub(crate) struct SimklPreview {
    created: Vec<SimklItem>,
    conflicts: Vec<SimklConflict>,
    unchanged: usize,
    skipped: Vec<SimklSkipped>,
    /// Series y películas que faltan por buscar en Trakt: salen al repetir la vista previa.
    remaining: usize,
}
#[derive(Deserialize, ToSchema)]
pub(crate) struct SimklImport {
    /// `entry_id` de los choques en los que gana Simkl.
    #[serde(default)]
    use_simkl: Vec<String>,
}
#[derive(Default, Serialize, ToSchema)]
pub(crate) struct SimklImportResult {
    created: usize,
    updated: usize,
    kept: usize,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Candidate {
    pub(crate) item: SimklItem,
    pub(crate) total: Option<i32>,
    pub(crate) cover: Option<String>,
    pub(crate) genres: Vec<String>,
    pub(crate) season: Option<String>,
    pub(crate) release: Option<ReleaseStatus>,
    original_title: String,
    seen: Option<(Uuid, SimklState)>,
}
impl Candidate {
    /// Su estado en la entrada con la que se compara: el progreso no puede pasar de su total.
    fn state_in(&self, entry: &Local) -> SimklState {
        let mut state = self.item.state;
        if let Some(total) = entry.total {
            state.progress = state.progress.map(|progress| progress.min(total));
        }
        state
    }
    /// AniList repite algún título entre temporadas: con el año se distinguen en la biblioteca.
    fn claim_title(&mut self, taken: &mut HashSet<String>) -> bool {
        if taken.insert(self.item.title.clone()) {
            return true;
        }
        let Some(year) = self.item.year else {
            return false;
        };
        let title: String = self.item.title.chars().take(490).collect();
        self.item.title = format!("{title} ({year})");
        taken.insert(self.item.title.clone())
    }
}
#[derive(sqlx::FromRow)]
pub(crate) struct Local {
    pub(crate) id: Uuid,
    r#type: EntryType,
    external_id: Option<String>,
    /// Solo en series y películas cuya ficha ya se ha descargado.
    imdb_id: Option<String>,
    title: String,
    year: Option<i32>,
    #[sqlx(flatten)]
    pub(crate) state: SimklState,
    pub(crate) total: Option<i32>,
}
impl Local {
    pub(crate) fn external_id(&self) -> Option<&str> {
        self.external_id.as_deref()
    }
}
struct Index<'a> {
    ids: HashMap<(EntryType, &'a str), &'a Local>,
    titles: HashMap<(EntryType, String), Vec<&'a Local>>,
}
impl<'a> Index<'a> {
    fn new(entries: &'a [Local]) -> Self {
        let mut index = Self {
            ids: HashMap::new(),
            titles: HashMap::new(),
        };
        // La consulta ordena por UUID para resolver duplicados siempre igual.
        for entry in entries {
            if let Some(id) = entry.external_id() {
                index.ids.entry((entry.r#type, id)).or_insert(entry);
            } else {
                let title = normalize_title(&entry.title);
                if !title.is_empty() {
                    let titles = index.titles.entry((entry.r#type, title)).or_default();
                    titles.push(entry);
                }
            }
        }
        index
    }
    fn matching(&self, c: &Candidate) -> Option<&Local> {
        let kind = c.item.r#type;
        // «Dune» (1984) no es «Dune» (2021). En el anime el año separa temporadas, no obras.
        let same_year = |entry: &&&Local| {
            let years = entry.year.zip(c.item.year);
            kind == EntryType::Anime || years.is_none_or(|(ours, theirs)| ours == theirs)
        };
        let by_title = |title: &str| {
            let entries = self.titles.get(&(kind, normalize_title(title)))?;
            entries.iter().find(same_year)
        };
        self.ids
            .get(&(kind, c.item.external_id.as_str()))
            .or_else(|| by_title(&c.item.title))
            .or_else(|| by_title(&c.original_title))
            .copied()
    }
}
fn differs(a: SimklState, b: SimklState) -> bool {
    a.status != b.status
        || a.progress.unwrap_or_default() != b.progress.unwrap_or_default()
        || (b.rating.is_some() && a.rating != b.rating)
}
pub(super) fn number(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn positive(v: &Value) -> Option<i64> {
    number(v).filter(|n| (1..=i32::MAX as i64).contains(n))
}
fn show(row: &Value) -> &Value {
    ["show", "anime", "movie"]
        .iter()
        .find_map(|key| row.get(key))
        .unwrap_or(row)
}
fn screen_ids(row: &Value) -> ScreenIds {
    let ids = &show(row)["ids"];
    ScreenIds {
        imdb: ids["imdb"]
            .as_str()
            .and_then(|id| Some((id, id.strip_prefix("tt")?)))
            .filter(|(_, n)| (1..=12).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
            .map(|(id, _)| id.into()),
        tmdb: positive(&ids["tmdb"]).map(|id| id.to_string()),
    }
}
fn read_status(kind: EntryType, row: &Value) -> Option<EntryStatus> {
    let status = match row["status"].as_str()? {
        "watching" => EntryStatus::Watching,
        "hold" => EntryStatus::OnHold,
        "completed" => EntryStatus::Completed,
        "dropped" | "notinteresting" => EntryStatus::Dropped,
        "plantowatch" => EntryStatus::PlanToWatch,
        _ => return None,
    };
    Some(if kind.allows(status) {
        status
    } else {
        EntryStatus::PlanToWatch
    })
}
fn candidate(
    kind: EntryType,
    row: &Value,
    info: Option<&SearchResult>,
    external_id: String,
    title: &str,
) -> Option<Candidate> {
    let status = read_status(kind, row)?;
    // En una obra en emisión, el total de Simkl impediría pasar del último episodio emitido.
    let ended = status == EntryStatus::Completed
        || info.is_some_and(|i| i.release_status == Some(ReleaseStatus::Finished));
    let theirs = positive(&row["total_episodes_count"])
        .filter(|_| ended)
        .map(|n| n as i32);
    let total = match (kind, info) {
        (EntryType::Movie, _) => Some(1),
        (EntryType::Anime, Some(info)) => info.progress_total.as_ref().and_then(|n| n.parse().ok()),
        _ => theirs,
    }
    .filter(|n| *n <= 99_999_999);
    let progress = match kind {
        EntryType::Movie => Some(i32::from(status == EntryStatus::Completed)),
        _ => number(&row["watched_episodes_count"])
            .map(|n| n.clamp(0, total.unwrap_or(99_999_999) as i64) as i32),
    };
    let rating = number(&row["user_rating"])
        .or_else(|| number(&row["rating"]))
        .filter(|n| (1..=10).contains(n))
        .map(|n| n as f64);
    let year = info
        .and_then(|i| i.year)
        .or_else(|| positive(&show(row)["year"]))
        .and_then(|n| n.try_into().ok());
    Some(Candidate {
        item: SimklItem {
            r#type: kind,
            external_id,
            title: info
                .map(|i| i.title.as_str())
                .filter(|s| *s != "Sin título")
                .unwrap_or(title)
                .chars()
                .take(500)
                .collect(),
            year,
            state: SimklState {
                status,
                progress,
                rating,
            },
        },
        original_title: title.into(),
        total,
        cover: info
            .and_then(|i| i.cover_image.clone())
            .filter(|s| s.chars().count() <= 500),
        genres: info.map(|i| i.genres.clone()).unwrap_or_default(),
        season: info.and_then(|i| i.season.map(|s| s.as_str().into())),
        release: info.and_then(|i| i.release_status),
        seen: None,
    })
}
fn rows(v: Value, list: &str) -> Result<Vec<Value>> {
    match v.get(list).or_else(|| v.as_array().map(|_| &v)) {
        Some(Value::Array(rows)) => Ok(rows.clone()),
        None if v.is_object() => Ok(vec![]),
        _ => Err(upstream()),
    }
}
/// Obra de Trakt de una fila de Simkl: su id y, si no estaba ya en la biblioteca, sus datos.
/// Vacío si Trakt no la tiene.
type ScreenWork = Option<(String, Option<SearchResult>)>;
impl Simkl {
    async fn lookup(&self, ids: HashSet<i64>, mal: bool) -> HashMap<i64, SearchResult> {
        let mut results = HashMap::new();
        for batch in ids.into_iter().collect::<Vec<_>>().chunks(50) {
            for (id_mal, item) in self.anilist.anime_batch(&self.http, batch, mal).await {
                let id = if mal {
                    id_mal
                } else {
                    item.external_id.as_ref().and_then(|s| s.parse().ok())
                };
                if let Some(id) = id {
                    results.insert(id, item);
                }
            }
        }
        results
    }
    /// Lo que ha cambiado en una lista. `prior` es lo que decía Simkl al leerla la última vez;
    /// sin él se pide entera.
    async fn changes(
        &self,
        pool: &PgPool,
        user: Uuid,
        grant: Uuid,
        (list, activity): (&str, &str),
        prior: Option<&Value>,
        activities: &Value,
    ) -> Result<Vec<Value>> {
        if prior.is_some_and(|old| old[activity] == activities[activity]) {
            return Ok(vec![]);
        }
        let date = prior.and_then(|old| old["all"].as_str());
        let get = async |path: &str| {
            let path = format!("{path}/{list}");
            rows(self.sync(pool, user, grant, &path, date, None).await?, list)
        };
        let mut items = get("all-items").await?;
        if date.is_some()
            && prior
                .is_some_and(|old| old[activity]["rated_at"] != activities[activity]["rated_at"])
        {
            for r in get("ratings").await? {
                let ids = &show(&r)["ids"];
                if let Some(item) = items.iter_mut().find(|i| {
                    ["simkl", "anilist", "mal"].iter().any(|k| {
                        positive(&ids[k]).is_some()
                            && positive(&ids[k]) == positive(&show(i)["ids"][k])
                    })
                }) {
                    item["user_rating"] = r.get("user_rating").unwrap_or(&r["rating"]).clone();
                } else {
                    items.push(r)
                }
            }
        }
        Ok(items)
    }
    /// Busca en Trakt las series y películas. Las que no salen en el resultado quedan pendientes:
    /// no ha dado tiempo o Trakt no responde.
    async fn screen_works(
        &self,
        items: &[(EntryType, Value)],
        entries: &[Local],
        deadline: Instant,
    ) -> HashMap<(EntryType, ScreenIds), ScreenWork> {
        let owned: HashMap<_, _> = entries
            .iter()
            .filter_map(|e| Some(((e.r#type, e.imdb_id.as_deref()?), e.external_id()?)))
            .collect();
        let work = |found: Option<SearchResult>| {
            let found = found?;
            Some((found.external_id.clone()?, Some(found)))
        };
        let mut works = HashMap::new();
        let mut unknown = Vec::new();
        for (kind, row) in items.iter().filter(|(kind, _)| *kind != EntryType::Anime) {
            let ids = screen_ids(row);
            let key = (*kind, ids);
            if read_status(*kind, row).is_none() || works.contains_key(&key) {
                continue;
            }
            let ids = &key.1;
            let ours = ids.imdb.as_deref().and_then(|id| owned.get(&(*kind, id)));
            let ours = ours.map(|id| id.to_string());
            if let Some(id) = ours {
                works.insert(key, Some((id, None)));
            } else if *ids == ScreenIds::default() {
                works.insert(key, None);
            } else if let Some(found) = self.catalog.known_screen(*kind, ids) {
                works.insert(key, work(found));
            } else if !unknown.contains(&key) {
                unknown.push(key);
            }
        }
        unknown.truncate(self.lookups.take(Instant::now(), unknown.len()));
        let mut lookups = stream::iter(unknown)
            .map(async |key| (self.catalog.find_screen(key.0, &key.1).await, key))
            .buffer_unordered(8);
        while let Ok(Some((found, key))) = timeout_at(deadline, lookups.next()).await {
            if let Ok(found) = found {
                works.insert(key, work(found));
            }
        }
        works
    }
    pub(crate) async fn preview(&self, pool: &PgPool, user: Uuid) -> Result<SimklPreview> {
        let deadline = Instant::now() + LOOKUP_DEADLINE;
        let (grant, prior) = db::snapshot(pool, user).await?.ok_or(CONNECT)?;
        let mut activities = self
            .sync(pool, user, grant, "activities", None, None)
            .await?;
        if !activities.is_object() {
            return Err(upstream());
        }
        let mut items = Vec::new();
        let mut read = Vec::new();
        for (kind, list, activity) in LISTS {
            if kind != EntryType::Anime && !self.catalog.has_trakt() {
                continue;
            }
            // Antes solo se leía el anime y no se apuntaba qué listas estaban leídas.
            let prior = prior.as_ref().filter(|old| match old["lists"].as_array() {
                Some(lists) => lists.iter().any(|name| name == list),
                None => kind == EntryType::Anime,
            });
            let changes = self
                .changes(pool, user, grant, (list, activity), prior, &activities)
                .await?;
            items.extend(changes.into_iter().map(|row| (kind, row)));
            read.push((kind, list));
        }
        let entries = db::entries(&mut *pool.acquire().await?, user, false).await?;
        let anime = || {
            let rows = items.iter().filter(|(kind, _)| *kind == EntryType::Anime);
            rows.map(|(_, row)| &show(row)["ids"])
        };
        let missing = anime()
            .filter(|ids| positive(&ids["anilist"]).is_none())
            .filter_map(|ids| positive(&ids["mal"]))
            .collect();
        let mal = self.lookup(missing, true).await;
        let index = Index::new(&entries);
        let ids = anime()
            .filter_map(|ids| positive(&ids["anilist"]))
            .filter(|id| {
                let key = (EntryType::Anime, id.to_string());
                !index.ids.contains_key(&(key.0, key.1.as_str()))
            })
            .collect();
        let anilist = self.lookup(ids, false).await;
        let screen = self.screen_works(&items, &entries, deadline).await;
        let mut preview = SimklPreview::default();
        let mut saved = Vec::new();
        let mut seen = HashSet::new();
        // Cuántas obras de Simkl se corresponden con cada entrada.
        let mut matches: HashMap<Uuid, (&Local, usize)> = HashMap::new();
        let mut titles: HashSet<String> = entries
            .iter()
            .filter(|e| e.r#type == EntryType::Anime)
            .map(|e| e.title.clone())
            .collect();
        for (kind, row) in items {
            let ids = &show(&row)["ids"];
            let title = show(&row)["title"].as_str().unwrap_or("Sin título");
            let mut skip = |title: &str, reason: &str| {
                preview.skipped.push(SimklSkipped {
                    title: title.into(),
                    reason: reason.into(),
                });
            };
            if read_status(kind, &row).is_none() {
                skip(title, "Estado desconocido en Simkl.");
                continue;
            }
            let (external, info) = if kind == EntryType::Anime {
                let id = positive(&ids["anilist"]);
                let info = match id {
                    Some(id) => anilist.get(&id),
                    None => positive(&ids["mal"]).and_then(|n| mal.get(&n)),
                };
                let external = id
                    .map(|n| n.to_string())
                    .or_else(|| info?.external_id.clone());
                let Some(external) = external else {
                    skip(title, "No se encontró el identificador de AniList.");
                    continue;
                };
                (external, info)
            } else {
                match screen.get(&(kind, screen_ids(&row))) {
                    Some(Some((external, info))) => (external.clone(), info.as_ref()),
                    Some(None) => {
                        skip(title, "No se encontró en Trakt.");
                        continue;
                    }
                    None => {
                        // Sin apuntarla como leída, la próxima vez se vuelve a pedir entera.
                        read.retain(|(list, _)| *list != kind);
                        preview.remaining += 1;
                        continue;
                    }
                }
            };
            let Some(mut c) = candidate(kind, &row, info, external.clone(), title) else {
                continue;
            };
            if !seen.insert((kind, external.clone())) {
                continue;
            }
            if let Some(e) = index.matching(&c) {
                c.seen = Some((e.id, e.state));
                matches.entry(e.id).or_insert((e, 0)).1 += 1;
            } else if kind != EntryType::Anime || c.claim_title(&mut titles) {
                preview.created.push(c.item.clone())
            } else {
                skip(&c.item.title, "Ya tienes otro anime con ese título.");
                continue;
            }
            saved.push(c)
        }
        saved.retain(|c| {
            let Some((id, _)) = c.seen else { return true };
            let (e, count) = matches[&id];
            let kind = c.item.r#type;
            if count > 1 {
                // Dos «Dune» y aquí una sin año: no se sabe cuál es. Sin apuntar la lista como
                // leída, vuelven a salir cuando la persona lo aclare.
                read.retain(|(list, _)| *list != kind);
                preview.skipped.push(SimklSkipped {
                    title: c.item.title.clone(),
                    reason: "Hay varias obras con ese título. Abre la tuya en GlyphLog y vincúlala a la que es.".into(),
                });
                return false;
            }
            let state = c.state_in(e);
            if differs(e.state, state) {
                preview.conflicts.push(SimklConflict {
                    r#type: kind,
                    external_id: c.item.external_id.clone(),
                    entry_id: e.id,
                    title: e.title.clone(),
                    glyphlog: e.state,
                    simkl: state,
                });
            } else {
                preview.unchanged += 1;
            }
            true
        });
        let lists: Vec<_> = read.iter().map(|(_, list)| list).collect();
        activities["lists"] = json!(lists);
        let nothing_to_review = preview.created.is_empty() && preview.conflicts.is_empty();
        let review = json!([&activities, saved]);
        db::save_preview(pool, user, grant, prior, review).await?;
        if nothing_to_review {
            // No hay nada que confirmar: la próxima vez basta con pedir lo que cambie.
            db::finish(&mut *pool.acquire().await?, user, activities).await?;
        }
        Ok(preview)
    }
    pub(crate) async fn import(
        &self,
        pool: &PgPool,
        user: Uuid,
        input: SimklImport,
    ) -> Result<SimklImportResult> {
        let mut tx = pool.begin().await?;
        if !db::claim(&mut tx, user).await? {
            return Err(ApiError::Conflict(
                "Hay un envío a Simkl en curso. Inténtalo de nuevo en unos segundos.",
            ));
        }
        let (preview, enabled) =
            db::lock_preview(&mut tx, user)
                .await?
                .ok_or(ApiError::Conflict(
                    "Genera otra vista previa de Simkl antes de importar.",
                ))?;
        let (activities, items): (Value, Vec<Candidate>) =
            serde_json::from_value(preview).map_err(|_| ApiError::Internal)?;
        let entries = db::entries(&mut tx, user, true).await?;
        let index = Index::new(&entries);
        let selected: HashSet<_> = input.use_simkl.into_iter().collect();
        let mut used = HashSet::new();
        let mut result = SimklImportResult::default();
        for c in items {
            let mut state = c.item.state;
            let id = if let Some(e) = index.matching(&c) {
                state = c.state_in(e);
                if !differs(e.state, state) {
                    continue;
                }
                // La web anterior, que solo conocía el anime, elegía por el id de AniList.
                let chosen = selected.contains(&e.id.to_string())
                    || (e.r#type == EntryType::Anime && selected.contains(&c.item.external_id));
                if c.seen != Some((e.id, e.state)) || !chosen || !used.insert(e.id) {
                    result.kept += 1;
                    continue;
                }
                state.rating = state.rating.or(e.state.rating);
                db::update(&mut tx, user, e.id, state).await?;
                result.updated += 1;
                e.id
            } else if c.seen.is_none()
                && let Some(id) = db::create(&mut tx, user, &c).await?
            {
                result.created += 1;
                id
            } else {
                result.kept += 1;
                continue;
            };
            if enabled {
                db::mark(&mut tx, user, id, &c.item.external_id, state, false).await?;
            }
        }
        db::finish(&mut tx, user, activities).await?;
        tx.commit().await?;
        Ok(result)
    }
}
