//! Completado de entradas con el catálogo en segundo plano: una tarea por cuenta y un tope de
//! pendientes, para que nadie acumule trabajo sin límite ni retrase a los demás. La cola vive
//! en memoria: si el proceso se reinicia, lo pendiente se queda sin completar.

use std::{
    collections::{HashMap, VecDeque, hash_map::Entry},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use sqlx::PgPool;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::{
    collection::EntryUpdate,
    details_service, entry_repository,
    entry_repository::EntryType,
    error::ApiError,
    external_search::{ExternalSearchService, StoredCatalogFields},
};

/// Pendientes por cuenta. Lo que pase de aquí se guarda sin completar.
pub(crate) const MAX_PENDING: usize = 1_000;

pub(crate) type Queues = Mutex<HashMap<Uuid, VecDeque<Job>>>;

/// Lo que hace falta de una entrada ya guardada para buscarla en el catálogo.
pub(crate) struct Job {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) kind: EntryType,
    pub(crate) stored: StoredCatalogFields,
    pub(crate) origin: Origin,
    /// La obra que es, si la importación ya la consultó en AniList.
    pub(crate) anilist_id: Option<String>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Origin {
    /// Trae también la portada del catálogo.
    Import,
    /// Un alta suelta: la portada la elige quien la crea y una serie completa su ficha.
    Creation,
}

/// Encola las entradas de una cuenta. Devuelve la tarea que las vacía si la ha arrancado esta
/// llamada, para que los tests la esperen; si la cuenta ya tenía una, una tarea ya terminada.
pub(crate) fn enqueue(
    pool: PgPool,
    catalog: Arc<ExternalSearchService>,
    user_id: Uuid,
    jobs: Vec<Job>,
) -> JoinHandle<()> {
    let start = {
        let mut queues = lock(&catalog);
        match queues.entry(user_id) {
            Entry::Occupied(mut queue) => {
                let room = MAX_PENDING.saturating_sub(queue.get().len());
                queue.get_mut().extend(jobs.into_iter().take(room));
                false
            }
            Entry::Vacant(_) if jobs.is_empty() => false,
            Entry::Vacant(queue) => {
                queue.insert(jobs.into_iter().take(MAX_PENDING).collect());
                true
            }
        }
    };
    if start {
        tokio::spawn(drain(pool, catalog, user_id))
    } else {
        tokio::spawn(async {})
    }
}

/// Olvida lo pendiente de una cuenta. Su tarea se para al ir a por la siguiente obra.
pub(crate) fn forget(catalog: &ExternalSearchService, user_id: Uuid) {
    lock(catalog).remove(&user_id);
}

fn lock(catalog: &ExternalSearchService) -> MutexGuard<'_, HashMap<Uuid, VecDeque<Job>>> {
    catalog
        .queues
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Si la tarea muere por un pánico, retira la clave: con ella puesta nadie arrancaría otra.
struct Worker {
    catalog: Arc<ExternalSearchService>,
    user_id: Uuid,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Al acabar bien, la clave ya se retiró y puede ser la de una tarea nueva.
        if std::thread::panicking() {
            forget(&self.catalog, self.user_id);
        }
    }
}

/// Una sola tarea por cuenta: en el turno común, las cuentas se alternan.
async fn drain(pool: PgPool, catalog: Arc<ExternalSearchService>, user_id: Uuid) {
    let _worker = Worker {
        catalog: catalog.clone(),
        user_id,
    };
    loop {
        let job = {
            let mut queues = lock(&catalog);
            let job = queues.get_mut(&user_id).and_then(VecDeque::pop_front);
            // Se retira bajo el mismo bloqueo: quien encole después arranca otra tarea.
            if job.is_none() {
                queues.remove(&user_id);
            }
            job
        };
        let Some(job) = job else {
            return;
        };
        let include_cover = job.origin == Origin::Import;
        let id = job.anilist_id.as_deref();
        if let Some(work) = id.and_then(|id| catalog.known_work(job.kind, id)) {
            if let Some(update) = work.into_update(job.kind, include_cover, job.stored) {
                apply(&pool, &catalog, user_id, &job, update).await;
            }
            continue;
        }
        match catalog
            .background_enrichment(&job.title, job.kind, include_cover, job.stored)
            .await
        {
            Ok(Some(update)) => apply(&pool, &catalog, user_id, &job, update).await,
            Ok(None) => {}
            Err(wait) => {
                // Sigue la primera de la cola, salvo que la cuenta se haya borrado.
                if let Some(queue) = lock(&catalog).get_mut(&user_id) {
                    queue.push_front(job);
                }
                tokio::time::sleep(wait).await;
            }
        }
    }
}

/// La conexión se pide solo para escribir: esperando al catálogo no se retiene ninguna.
pub(crate) async fn apply(
    pool: &PgPool,
    catalog: &ExternalSearchService,
    user_id: Uuid,
    job: &Job,
    update: EntryUpdate,
) {
    let result = async {
        let mut db = pool.acquire().await?;
        let searched = (job.title.as_str(), job.kind);
        entry_repository::enrich_owned(&mut db, user_id, job.id, searched, update).await?;
        drop(db);
        if job.origin == Origin::Creation {
            details_service::fill_screen(pool, catalog, user_id, job.id).await?;
        }
        Ok::<(), ApiError>(())
    };
    if result.await.is_err() {
        eprintln!("No se pudo completar una entrada con el catálogo");
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use axum::{Router, http::StatusCode, routing::post};

    use super::*;
    use crate::{external_search::CatalogSettings, support_tests::serve};

    fn jobs(count: usize) -> Vec<Job> {
        (0..count)
            .map(|n| Job {
                id: Uuid::new_v4(),
                title: format!("Obra {n}"),
                kind: EntryType::Anime,
                stored: StoredCatalogFields::default(),
                origin: Origin::Import,
                anilist_id: None,
            })
            .collect()
    }

    #[tokio::test]
    async fn an_account_has_one_worker_and_a_bounded_queue() {
        let calls = Arc::new(AtomicUsize::new(0));
        let app = Router::new().route(
            "/",
            post({
                let calls = calls.clone();
                move || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    // No contesta: la tarea se queda en la primera obra.
                    std::future::pending::<()>()
                }
            }),
        );
        let catalog = Arc::new(ExternalSearchService::new(CatalogSettings {
            anilist_url: serve(app).await,
            ..CatalogSettings::default()
        }));
        // Sin coincidencias no se escribe nada: la base de datos no llega a usarse.
        let pool = PgPool::connect_lazy("postgresql://nadie@127.0.0.1:1/nada").unwrap();
        let user = Uuid::new_v4();
        let pending = || catalog.queues.lock().unwrap().get(&user).map(VecDeque::len);

        drop(enqueue(
            pool.clone(),
            catalog.clone(),
            user,
            jobs(MAX_PENDING + 5),
        ));
        assert_eq!(pending(), Some(MAX_PENDING));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(pending(), Some(MAX_PENDING - 1));
        drop(enqueue(pool.clone(), catalog.clone(), user, jobs(10)));
        assert_eq!(pending(), Some(MAX_PENDING));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Borrar la cuenta deja la cola vacía.
        forget(&catalog, user);
        assert_eq!(pending(), None);
    }

    #[tokio::test]
    async fn a_rate_limited_work_goes_back_to_the_queue() {
        let calls = Arc::new(AtomicUsize::new(0));
        let app = Router::new().route(
            "/",
            post({
                let calls = calls.clone();
                move || async move {
                    // Tres segundos: más de lo que se espera dentro de una petición.
                    if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                        (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "3")], "{}")
                    } else {
                        (StatusCode::OK, [("retry-after", "0")], "{\"data\":{}}")
                    }
                }
            }),
        );
        let catalog = Arc::new(ExternalSearchService::new(CatalogSettings {
            anilist_url: serve(app).await,
            ..CatalogSettings::default()
        }));
        let pool = PgPool::connect_lazy("postgresql://nadie@127.0.0.1:1/nada").unwrap();
        let user = Uuid::new_v4();

        let worker = enqueue(pool, catalog.clone(), user, jobs(1));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            catalog.queues.lock().unwrap().get(&user).map(VecDeque::len),
            Some(1)
        );
        worker.await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(catalog.queues.lock().unwrap().is_empty());
    }
}
