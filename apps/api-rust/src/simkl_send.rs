use super::*;
use crate::{
    details_service,
    work::{DetailSource, Work, WorkSeason},
};
use EntryStatus::*;
use futures_util::{StreamExt, future::join_all, stream};
use std::time::Instant;

const HISTORY: &str = "history?skip_auto_watching=yes";
const REMOVE: &str = "history/remove";

struct Step<'a> {
    entry: &'a db::Pending,
    path: &'static str,
    payload: Value,
    sent: SimklState,
}

/// Una entrada pendiente y cómo la conoce Simkl.
struct Outgoing<'a> {
    entry: &'a db::Pending,
    /// Vacío si la obra no tiene ningún id que Simkl entienda.
    ids: Value,
    /// Aquí los episodios de una serie se cuentan seguidos; en Simkl, por temporadas.
    seasons: Vec<WorkSeason>,
}

impl Outgoing<'_> {
    /// Añade a `payload` los episodios que van después de `from` y hasta `to`. `false` si no
    /// se conoce ninguno: una temporada que Trakt todavía no tiene.
    fn add_episodes(&self, payload: &mut Value, from: i32, to: i32) -> bool {
        let numbers = |from: i32, to: i32| -> Vec<Value> {
            (from + 1..=to)
                .map(|number| json!({"number":number}))
                .collect()
        };
        if self.entry.r#type != EntryType::Series {
            payload["episodes"] = json!(numbers(from, to));
            return from < to;
        }
        let mut before = 0;
        let mut seasons = Vec::new();
        for season in &self.seasons {
            let episodes = season.episodes as i32;
            let watched = numbers((from - before).max(0), (to - before).min(episodes));
            if !watched.is_empty() {
                seasons.push(json!({"number":season.number,"episodes":watched}));
            }
            before += episodes;
        }
        let found = !seasons.is_empty();
        payload["seasons"] = json!(seasons);
        // Trakt reparte las temporadas como TMDB; Simkl, por defecto, como TVDB.
        payload["use_tmdb_seasons"] = json!(true);
        found
    }

    /// Hasta dónde se puede contar el progreso. Lo visto de una temporada que Trakt todavía no
    /// tiene se queda pendiente: viaja cuando aparezca.
    fn reachable(&self) -> i32 {
        let seen = self.entry.state.progress.unwrap_or_default();
        if self.entry.r#type != EntryType::Series {
            return seen;
        }
        let known: i32 = self
            .seasons
            .iter()
            .map(|season| season.episodes as i32)
            .sum();
        seen.min(known.max(self.entry.old_progress.unwrap_or_default()))
    }

    fn has_unknown_episodes(&self) -> bool {
        self.reachable() < self.entry.state.progress.unwrap_or_default()
    }

    // Sin episodios, Simkl elimina la obra completa de la biblioteca.
    fn removal(&self, from: i32, to: i32) -> Option<Value> {
        let mut payload = json!({"ids":self.ids});
        (self.entry.r#type != EntryType::Movie
            && to >= 0
            && self.add_episodes(&mut payload, to, from))
        .then_some(payload)
    }
}

/// Lo que hay que enviar y cómo queda la entrada en Simkl después.
fn steps<'a>(out: &Outgoing<'a>) -> (Vec<Step<'a>>, SimklState) {
    let e = out.entry;
    let ids = &out.ids;
    let mut actions = vec![];
    let mut current = e.state;
    if ids.is_null() {
        return (actions, current);
    }
    let before = e.old_progress.unwrap_or_default();
    if out.has_unknown_episodes() {
        current.progress = Some(out.reachable());
        if current.status == Completed && e.old_status != Some(Completed) {
            // Completarla marcaría en Simkl episodios que aquí no se pueden nombrar.
            current.status = Watching;
        }
    }
    // Guardar también los avances parciales permite continuar en la siguiente pasada.
    let target = current.progress.unwrap_or_default();
    // Reiniciar o volver a ver una obra completada no es corregir una errata: desmarcar
    // esos episodios borraría en Simkl su historial, con las fechas.
    let corrects = target > 0 && e.old_status != Some(Completed);
    let after = if target >= before || corrects {
        target.clamp(before - 500, before + 500)
    } else {
        target
    };
    if after != target {
        current.progress = Some(after);
        current.status = Watching;
    }
    let status = match current.status {
        Watching => "watching",
        Completed => "completed",
        PlanToWatch => "plantowatch",
        OnHold => "hold",
        Dropped => "dropped",
    };
    let mut sent = SimklState {
        status: e.old_status.unwrap_or(current.status),
        progress: e.old_progress,
        rating: e.old_rating,
    };
    if corrects && let Some(payload) = out.removal(before, after) {
        sent.progress = current.progress;
        actions.push(Step {
            entry: e,
            path: REMOVE,
            payload,
            sent,
        });
    }
    let mut payload = json!({"ids":ids,"status":status,"watched_at":e.updated_at});
    let advances = after > before
        && e.r#type != EntryType::Movie
        && out.add_episodes(&mut payload, before, after);
    if !advances && let Some(payload) = payload.as_object_mut() {
        // Completar una obra sin nombrar episodios los marca todos.
        payload
            .retain(|key, _| !matches!(key.as_str(), "episodes" | "seasons" | "use_tmdb_seasons"));
    }
    if advances || (current.status == Completed && e.old_status != Some(Completed)) {
        sent.status = current.status;
        sent.progress = current.progress;
        if let Some(rating) = current.rating
            && current.rating != e.old_rating
        {
            payload["rating"] = json!(rating.round().clamp(1., 10.) as i32);
            sent.rating = current.rating;
        }
        actions.push(Step {
            entry: e,
            path: HISTORY,
            payload,
            sent,
        });
    } else if Some(current.status) != e.old_status {
        sent.status = current.status;
        sent.progress = current.progress;
        actions.push(Step {
            entry: e,
            path: "add-to-list",
            payload: json!({"ids":ids,"to":status}),
            sent,
        });
    }
    if current.rating != sent.rating {
        let (path, payload) = if let Some(r) = current.rating {
            (
                "ratings",
                json!({"ids":ids,"rating":r.round().clamp(1.,10.) as i32}),
            )
        } else {
            ("ratings/remove", json!({"ids":ids}))
        };
        actions.push(Step {
            entry: e,
            path,
            payload,
            sent: current,
        });
    }
    (actions, current)
}

/// Simkl responde 201 también a lo que no encuentra, y devuelve lo que se le envió.
fn not_found(response: &Value, ids: &Value) -> bool {
    let same = |item: &Value| match (&ids["imdb"], number(&ids["anilist"])) {
        (Value::String(imdb), _) => item["ids"]["imdb"] == *imdb,
        (_, id) => id.is_some() && number(&item["ids"]["anilist"]) == id,
    };
    ["shows", "movies", "anime", "episodes"]
        .iter()
        .filter_map(|kind| response["not_found"][kind].as_array())
        .flatten()
        .any(same)
}

/// Simkl separa las películas de lo demás.
fn body(group: &[&Step]) -> Value {
    let (movies, shows): (Vec<&Step>, Vec<&Step>) = group
        .iter()
        .partition(|s| s.entry.r#type == EntryType::Movie);
    let mut body = json!({});
    for (kind, steps) in [("shows", shows), ("movies", movies)] {
        if !steps.is_empty() {
            body[kind] = json!(steps.iter().map(|s| &s.payload).collect::<Vec<_>>());
        }
    }
    body
}

impl Simkl {
    pub(super) async fn send_user(&self, pool: &PgPool, user: Uuid, grant: Uuid) -> Result<()> {
        let mut lock = pool.begin().await?;
        if !db::claim(&mut lock, user).await? {
            return Ok(());
        }
        let result = self.send_pending(pool, user, grant).await;
        // También si falla: al soltar la transacción sin más, el bloqueo tarda en liberarse.
        lock.commit().await?;
        result
    }
    async fn send_pending(&self, pool: &PgPool, user: Uuid, grant: Uuid) -> Result<()> {
        for chunk in db::pending(pool, user).await?.chunks(50) {
            self.send_batch(pool, user, grant, chunk).await?;
        }
        Ok(())
    }
    /// Vacío si aún no se sabe cómo llama Simkl a la obra: se intenta en la siguiente pasada.
    async fn outgoing<'a>(
        &self,
        pool: &PgPool,
        entry: &'a db::Pending,
    ) -> Result<Option<Outgoing<'a>>> {
        let out = |ids, seasons| {
            Ok(Some(Outgoing {
                entry,
                ids,
                seasons,
            }))
        };
        if entry.r#type == EntryType::Anime {
            let id = entry.external_id.parse::<i64>();
            return out(id.map_or(Value::Null, |id| json!({"anilist":id})), vec![]);
        }
        let row = details_service::load(
            pool,
            &self.catalog,
            DetailSource::Trakt,
            entry.r#type,
            &entry.external_id,
            Work::default(),
        )
        .await?;
        let Some(row) = row else { return Ok(None) };
        let imdb = row.work.imdb_id;
        out(
            imdb.map_or(Value::Null, |id| json!({"imdb":id})),
            row.work.seasons,
        )
    }
    async fn send_batch(
        &self,
        pool: &PgPool,
        user: Uuid,
        grant: Uuid,
        entries: &[db::Pending],
    ) -> Result<()> {
        let mut actions = Vec::new();
        let mut settled = Vec::new();
        let mut unsent = HashSet::new();
        let mut known = Vec::new();
        // De ocho en ocho: cada obra que no esté al día son varias peticiones a Trakt.
        for group in entries.chunks(8) {
            known.extend(join_all(group.iter().map(|entry| self.outgoing(pool, entry))).await);
        }
        for out in known {
            let Some(out) = out? else { continue };
            let entry = out.entry;
            let (steps, state) = steps(&out);
            if out.ids.is_null() || out.has_unknown_episodes() {
                unsent.insert(entry.id);
            }
            if steps.is_empty() {
                // Un reinicio no se envía: se anota para no volver a compararlo en cada pasada.
                let unsent = unsent.contains(&entry.id);
                if entry.old_unsent != Some(unsent) || entry.old_state() != Some(state) {
                    settled.push((entry.id, entry.external_id.as_str(), state, unsent));
                }
            }
            actions.extend(steps);
        }
        if !settled.is_empty() {
            db::checkpoint(pool, user, grant, &settled).await?;
        }
        let mut failed = HashSet::new();
        for path in [REMOVE, HISTORY, "add-to-list", "ratings", "ratings/remove"] {
            let mut groups = Vec::new();
            let batch: Vec<_> = actions
                .iter()
                .filter(|s| s.path == path && !failed.contains(&s.entry.id))
                .collect();
            if !batch.is_empty() {
                groups.push(batch.as_slice());
                while let Some(group) = groups.pop() {
                    let result = self
                        .sync(pool, user, grant, path, None, Some(&body(group)))
                        .await;
                    let permanent = match result {
                        Ok(response) => {
                            // Desmarcar un episodio que Simkl no tiene ya es lo que se quería.
                            if path != REMOVE && path != "ratings/remove" {
                                let missing = group
                                    .iter()
                                    .filter(|s| not_found(&response, &s.payload["ids"]));
                                unsent.extend(missing.map(|s| s.entry.id));
                            }
                            false
                        }
                        Err(ApiError::BadRequest(_)) if group.len() > 1 => {
                            let (left, right) = group.split_at(group.len() / 2);
                            groups.push(right);
                            groups.push(left);
                            continue;
                        }
                        Err(ApiError::BadRequest(_)) => {
                            failed.insert(group[0].entry.id);
                            unsent.insert(group[0].entry.id);
                            true
                        }
                        Err(e) => return Err(e),
                    };
                    let synced: Vec<_> = group
                        .iter()
                        .map(|s| {
                            (
                                s.entry.id,
                                s.entry.external_id.as_str(),
                                if permanent { s.entry.state } else { s.sent },
                                unsent.contains(&s.entry.id),
                            )
                        })
                        .collect();
                    db::checkpoint(pool, user, grant, &synced).await?;
                }
            }
        }
        Ok(())
    }
    pub(super) async fn pass(
        &self,
        pool: &PgPool,
        backoff: &mut HashMap<Uuid, (Instant, u32)>,
    ) -> Result<()> {
        let users = db::users(pool).await?;
        let now = Instant::now();
        let ready = users
            .into_iter()
            .filter(|(_, grant)| backoff.get(grant).is_none_or(|(until, _)| *until <= now))
            .collect::<Vec<_>>();
        let mut jobs = stream::iter(ready)
            .map(|(user, grant)| async move { (grant, self.send_user(pool, user, grant).await) })
            .buffer_unordered(4);
        while let Some((grant, result)) = jobs.next().await {
            if result.is_err() {
                let tries = backoff.get(&grant).map_or(1, |(_, n)| (n + 1).min(6));
                backoff.insert(
                    grant,
                    (Instant::now() + Duration::from_secs(30 << tries), tries),
                );
            } else {
                backoff.remove(&grant);
            }
        }
        Ok(())
    }
}
pub async fn run_simkl(pool: PgPool) {
    let Some(service) = Simkl::from_env(Arc::new(ExternalSearchService::from_env())) else {
        return;
    };
    let mut backoff = HashMap::new();
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        if service.pass(&pool, &mut backoff).await.is_err() {
            eprintln!("No se pudieron consultar los cambios pendientes de Simkl.");
        }
    }
}
#[cfg(test)]
fn outgoing_series(old: (EntryStatus, i32), new: (EntryStatus, i32)) -> db::Pending {
    db::Pending {
        id: Uuid::nil(),
        r#type: EntryType::Series,
        external_id: "1".into(),
        updated_at: Utc::now(),
        state: SimklState {
            status: new.0,
            progress: Some(new.1),
            rating: None,
        },
        old_status: Some(old.0),
        old_progress: Some(old.1),
        old_rating: None,
        old_unsent: Some(false),
    }
}
#[cfg(test)]
fn known(entry: &db::Pending) -> Outgoing<'_> {
    let season = |number, episodes| WorkSeason {
        number,
        episodes,
        pending: vec![],
    };
    Outgoing {
        entry,
        ids: json!({"imdb":"tt1"}),
        seasons: vec![season(1, 3), season(2, 2)],
    }
}
#[test]
fn removal_always_names_episodes() {
    let mut entry = outgoing_series((Watching, 0), (Watching, 0));
    for (from, to) in [(2, 2), (1, 2), (0, -1), (9, 5)] {
        assert!(known(&entry).removal(from, to).is_none(), "{from} {to}");
    }
    let removal = known(&entry).removal(4, 2).unwrap();
    assert_eq!(
        removal["seasons"],
        json!([{"number":1,"episodes":[{"number":3}]},{"number":2,"episodes":[{"number":1}]}])
    );
    entry.r#type = EntryType::Movie;
    assert!(known(&entry).removal(1, 0).is_none());
    entry.r#type = EntryType::Anime;
    assert!(known(&entry).removal(2, 2).is_none());
    assert_eq!(
        known(&entry).removal(2, 0).unwrap()["episodes"],
        json!([{"number":1},{"number":2}])
    );
}
#[test]
fn episodes_nobody_knows_are_never_sent_as_the_whole_series() {
    // Trakt aún no tiene la temporada: no hay episodios que nombrar.
    for status in [Watching, Completed] {
        let entry = outgoing_series((Watching, 5), (status, 7));
        let out = known(&entry);
        let (sent, state) = steps(&out);
        assert!(sent.is_empty() && out.has_unknown_episodes());
        assert!((state.status, state.progress) == (Watching, Some(5)));
    }
    // Lo que sí tiene viaja ya; el resto sigue pendiente.
    let entry = outgoing_series((Watching, 4), (Completed, 7));
    let (sent, state) = steps(&known(&entry));
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].payload["status"], "watching");
    assert_eq!(
        sent[0].payload["seasons"],
        json!([{"number":2,"episodes":[{"number":2}]}])
    );
    assert!((state.status, state.progress) == (Watching, Some(5)));

    let entry = outgoing_series((Watching, 7), (OnHold, 6));
    let (sent, _) = steps(&known(&entry));
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, "add-to-list");

    let entry = outgoing_series((Watching, 4), (Completed, 5));
    let (sent, _) = steps(&known(&entry));
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].payload["seasons"],
        json!([{"number":2,"episodes":[{"number":2}]}])
    );
    assert_eq!(sent[0].payload["use_tmdb_seasons"], true);
}
