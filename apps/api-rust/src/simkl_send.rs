use super::*;
use EntryStatus::*;
use futures_util::{StreamExt, stream};
use std::time::Instant;

const HISTORY: &str = "history?skip_auto_watching=yes";
const REMOVE: &str = "history/remove";

struct Step<'a> {
    entry: &'a db::Pending,
    path: &'static str,
    payload: Value,
    sent: SimklState,
}

fn episodes(from: i32, to: i32) -> Vec<Value> {
    (from + 1..=to)
        .map(|number| json!({"number":number}))
        .collect()
}

// Sin episodios, Simkl elimina la obra completa de la biblioteca.
fn removal(id: i64, from: i32, to: i32) -> Option<Value> {
    (from > to && to >= 0).then(|| json!({"ids":{"anilist":id},"episodes":episodes(to,from)}))
}

fn steps(e: &db::Pending) -> Vec<Step<'_>> {
    let mut actions = vec![];
    let Ok(id) = e.external_id.parse::<i64>() else {
        return actions;
    };
    let mut current = e.state;
    let before = e.old_progress.unwrap_or_default();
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
    let ids = json!({"anilist":id});
    let mut sent = SimklState {
        status: e.old_status.unwrap_or(current.status),
        progress: e.old_progress,
        rating: e.old_rating,
    };
    if let Some(payload) = removal(id, before, after).filter(|_| corrects) {
        sent.progress = current.progress;
        actions.push(Step {
            entry: e,
            path: REMOVE,
            payload,
            sent,
        });
    }
    if after > before || (current.status == Completed && e.old_status != Some(Completed)) {
        let mut payload = json!({"ids":ids,"status":status,"watched_at":e.updated_at});
        if after > before {
            payload["episodes"] = json!(episodes(before, after));
        }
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
    actions
}

/// Simkl responde 201 también a lo que no encuentra, y devuelve lo que se le envió.
fn not_found(response: &Value, external_id: &str) -> bool {
    ["shows", "anime", "episodes"]
        .iter()
        .filter_map(|kind| response["not_found"][kind].as_array())
        .flatten()
        .any(|item| number(&item["ids"]["anilist"]) == external_id.parse().ok())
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
    async fn send_batch(
        &self,
        pool: &PgPool,
        user: Uuid,
        grant: Uuid,
        entries: &[db::Pending],
    ) -> Result<()> {
        let mut actions = Vec::new();
        let mut settled = Vec::new();
        for entry in entries {
            let steps = steps(entry);
            if steps.is_empty() {
                // Un reinicio no se envía: se anota para no volver a compararlo en cada pasada.
                settled.push((entry.id, entry.external_id.as_str(), entry.state, false));
            }
            actions.extend(steps);
        }
        if !settled.is_empty() {
            db::checkpoint(pool, user, grant, &settled).await?;
        }
        let mut failed = HashSet::new();
        let mut unsent = HashSet::new();
        for path in [REMOVE, HISTORY, "add-to-list", "ratings", "ratings/remove"] {
            let mut groups = Vec::new();
            let batch: Vec<_> = actions
                .iter()
                .filter(|s| s.path == path && !failed.contains(&s.entry.id))
                .collect();
            if !batch.is_empty() {
                groups.push(batch.as_slice());
                while let Some(group) = groups.pop() {
                    let body = json!({"shows":group.iter().map(|s|&s.payload).collect::<Vec<_>>()});
                    let result = self.sync(pool, user, grant, path, None, Some(&body)).await;
                    let permanent = match result {
                        Ok(response) => {
                            // Desmarcar un episodio que Simkl no tiene ya es lo que se quería.
                            if path != REMOVE && path != "ratings/remove" {
                                let missing = group
                                    .iter()
                                    .filter(|s| not_found(&response, &s.entry.external_id));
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
    let Some(service) = Simkl::from_env() else {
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
#[test]
fn removal_always_names_episodes() {
    assert!(removal(1, 2, 2).is_none());
    assert!(removal(1, 1, 2).is_none());
    assert!(removal(1, 0, -1).is_none());
    assert_eq!(
        removal(1, 2, 0).unwrap()["episodes"],
        json!([{"number":1},{"number":2}])
    );
}
