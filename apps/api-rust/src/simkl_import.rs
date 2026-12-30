use super::*;
use crate::{catalog_clients::SearchResult, title_match::normalize_title};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, ToSchema, sqlx::FromRow)]
pub(crate) struct SimklState {
    pub(crate) status: EntryStatus,
    #[schema(required)]
    pub(crate) progress: Option<i32>,
    #[schema(required)]
    pub(crate) rating: Option<f64>,
}
#[derive(Serialize, Deserialize, Clone, ToSchema)]
pub(crate) struct SimklItem {
    pub(crate) external_id: String,
    pub(crate) title: String,
    #[schema(required)]
    pub(crate) year: Option<i32>,
    pub(crate) state: SimklState,
}
#[derive(Serialize, ToSchema)]
struct SimklConflict {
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
}
#[derive(Deserialize, ToSchema)]
pub(crate) struct SimklImport {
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
    pub(crate) release: Option<crate::entry_repository::ReleaseStatus>,
    original_title: String,
    seen: Option<(Uuid, SimklState)>,
}
impl Candidate {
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
    external_id: Option<String>,
    title: String,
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
    ids: HashMap<&'a str, &'a Local>,
    titles: HashMap<String, &'a Local>,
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
                index.ids.entry(id).or_insert(entry);
            } else {
                let title = normalize_title(&entry.title);
                if !title.is_empty() {
                    index.titles.entry(title).or_insert(entry);
                }
            }
        }
        index
    }
    fn matching(&self, c: &Candidate) -> Option<&Local> {
        self.ids
            .get(c.item.external_id.as_str())
            .or_else(|| self.titles.get(&normalize_title(&c.item.title)))
            .or_else(|| self.titles.get(&normalize_title(&c.original_title)))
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
    row.get("show").or_else(|| row.get("anime")).unwrap_or(row)
}
fn candidate(
    row: &Value,
    info: Option<&SearchResult>,
    external_id: String,
    title: &str,
) -> Option<Candidate> {
    let status = match row["status"].as_str()? {
        "watching" => EntryStatus::Watching,
        "hold" => EntryStatus::OnHold,
        "completed" => EntryStatus::Completed,
        "dropped" | "notinteresting" => EntryStatus::Dropped,
        "plantowatch" => EntryStatus::PlanToWatch,
        _ => return None,
    };
    // En una obra en emisión, el total de Simkl impediría pasar del último episodio emitido.
    let total = match info {
        Some(info) => info.progress_total.as_ref().and_then(|n| n.parse().ok()),
        None => positive(&row["total_episodes_count"])
            .filter(|_| status == EntryStatus::Completed)
            .map(|n| n as i32),
    }
    .filter(|n| *n <= 99_999_999);
    let progress = number(&row["watched_episodes_count"])
        .map(|n| n.clamp(0, total.unwrap_or(99_999_999) as i64) as i32);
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
fn rows(v: Value) -> Result<Vec<Value>> {
    match v.get("anime").or_else(|| v.as_array().map(|_| &v)) {
        Some(Value::Array(rows)) => Ok(rows.clone()),
        None if v.is_object() => Ok(vec![]),
        _ => Err(upstream()),
    }
}
impl Simkl {
    async fn lookup(&self, ids: HashSet<i64>, mal: bool) -> HashMap<i64, SearchResult> {
        let mut results = HashMap::new();
        for batch in ids.into_iter().collect::<Vec<_>>().chunks(50) {
            for (id_mal, item) in self.catalog.anime_batch(&self.http, batch, mal).await {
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
    pub(crate) async fn preview(&self, pool: &PgPool, user: Uuid) -> Result<SimklPreview> {
        let (grant, prior) = db::snapshot(pool, user).await?.ok_or(CONNECT)?;
        let activities = self
            .sync(pool, user, grant, "activities", None, None)
            .await?;
        if !activities.is_object() {
            return Err(upstream());
        }
        let date = prior.as_ref().and_then(|v| v["all"].as_str());
        let mut items = Vec::new();
        if prior
            .as_ref()
            .is_none_or(|old| old["anime"] != activities["anime"])
        {
            items = rows(
                self.sync(pool, user, grant, "all-items/anime", date, None)
                    .await?,
            )?;
            if date.is_some()
                && prior
                    .as_ref()
                    .is_some_and(|old| old["anime"]["rated_at"] != activities["anime"]["rated_at"])
            {
                let ratings = rows(
                    self.sync(pool, user, grant, "ratings/anime", date, None)
                        .await?,
                )?;
                for r in ratings {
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
        }
        let entries = db::entries(&mut *pool.acquire().await?, user, false).await?;
        let missing = items
            .iter()
            .map(|r| &show(r)["ids"])
            .filter(|ids| positive(&ids["anilist"]).is_none())
            .filter_map(|ids| positive(&ids["mal"]))
            .collect();
        let mal = self.lookup(missing, true).await;
        let index = Index::new(&entries);
        let ids = items
            .iter()
            .filter_map(|r| positive(&show(r)["ids"]["anilist"]))
            .filter(|id| !index.ids.contains_key(id.to_string().as_str()))
            .collect();
        let catalog = self.lookup(ids, false).await;
        let mut preview = SimklPreview::default();
        let mut saved = Vec::new();
        let mut seen = HashSet::new();
        let mut titles: HashSet<String> = entries.iter().map(|e| e.title.clone()).collect();
        for row in items {
            let ids = &show(&row)["ids"];
            let title = show(&row)["title"].as_str().unwrap_or("Sin título");
            let id = positive(&ids["anilist"]);
            let info = if let Some(id) = id {
                catalog.get(&id)
            } else {
                positive(&ids["mal"]).and_then(|n| mal.get(&n))
            };
            let Some(external) = id
                .map(|n| n.to_string())
                .or_else(|| info?.external_id.clone())
            else {
                preview.skipped.push(SimklSkipped {
                    title: title.into(),
                    reason: "No se encontró el identificador de AniList.".into(),
                });
                continue;
            };
            let Some(mut c) = candidate(&row, info, external.clone(), title) else {
                preview.skipped.push(SimklSkipped {
                    title: title.into(),
                    reason: "Estado desconocido en Simkl.".into(),
                });
                continue;
            };
            if !seen.insert(external.clone()) {
                continue;
            }
            if let Some(e) = index.matching(&c) {
                c.seen = Some((e.id, e.state));
                if differs(e.state, c.item.state) {
                    preview.conflicts.push(SimklConflict {
                        external_id: external,
                        entry_id: e.id,
                        title: e.title.clone(),
                        glyphlog: e.state,
                        simkl: c.item.state,
                    });
                } else {
                    preview.unchanged += 1;
                }
            } else if c.claim_title(&mut titles) {
                preview.created.push(c.item.clone())
            } else {
                preview.skipped.push(SimklSkipped {
                    title: c.item.title,
                    reason: "Ya tienes otro anime con ese título.".into(),
                });
                continue;
            }
            saved.push(c)
        }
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
                if !differs(e.state, state) {
                    continue;
                }
                if c.seen != Some((e.id, e.state))
                    || !selected.contains(&c.item.external_id)
                    || !used.insert(e.id)
                {
                    result.kept += 1;
                    continue;
                }
                state.rating = state.rating.or(e.state.rating);
                state.progress = state.progress.map(|p| p.min(e.total.unwrap_or(i32::MAX)));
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
