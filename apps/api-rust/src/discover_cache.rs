//! Caché en memoria de los datos públicos de descubrimiento (ADR-021).
//!
//! Cada clave guarda el último resultado correcto del origen. Un resultado de menos de
//! `fresh_for` se sirve sin llamar al origen; uno de menos de `stale_for` se sirve marcado
//! como `stale` cuando la recarga falla. Tras un fallo no se vuelve a llamar al origen hasta
//! que pasa `failure_backoff` (o el `Retry-After` de un 429, como mucho `max_retry_after`).
//! Las peticiones simultáneas a una clave sin datos frescos esperan a una sola recarga.

use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};

use chrono::{DateTime, TimeDelta, Utc};
use tokio::time::Instant;

/// Reloj inyectable: los tests adelantan el tiempo sin esperar.
pub(crate) type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

pub(crate) fn system_clock() -> Clock {
    Arc::new(Utc::now)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CachePolicy {
    pub(crate) fresh_for: Duration,
    pub(crate) stale_for: Duration,
    pub(crate) failure_backoff: Duration,
    pub(crate) max_retry_after: Duration,
    /// Tiempo máximo que una petición espera al origen, incluida la espera a otra recarga.
    pub(crate) budget: Duration,
}

impl Default for CachePolicy {
    fn default() -> Self {
        Self {
            fresh_for: Duration::from_secs(3 * 3600),
            stale_for: Duration::from_secs(24 * 3600),
            failure_backoff: Duration::from_secs(60),
            max_retry_after: Duration::from_secs(600),
            budget: Duration::from_secs(8),
        }
    }
}

/// Fallo de una recarga del origen.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LoadError {
    /// Error de red, timeout, respuesta no 200 o cuerpo inválido.
    Failed,
    /// El origen respondió 429, con el `Retry-After` en segundos si lo indicó.
    RateLimited(Option<Duration>),
}

/// No hay datos válidos y el origen no los ha dado.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Unavailable;

/// Datos servidos desde la caché.
pub(crate) struct Cached<T> {
    pub(crate) data: Arc<T>,
    /// Momento en que se obtuvieron los datos del origen.
    pub(crate) fetched_at: DateTime<Utc>,
    /// `true` si los datos tienen más de `fresh_for` porque la recarga falló.
    pub(crate) stale: bool,
}

impl<T> Clone for Cached<T> {
    fn clone(&self) -> Self {
        Self {
            data: self.data.clone(),
            fetched_at: self.fetched_at,
            stale: self.stale,
        }
    }
}

pub(crate) struct DiscoverCache<T> {
    policy: CachePolicy,
    clock: Clock,
    slots: Mutex<HashMap<String, Slot<T>>>,
}

struct Slot<T> {
    value: Option<(Arc<T>, DateTime<Utc>)>,
    retry_at: Option<DateTime<Utc>>,
    loading: Arc<tokio::sync::Mutex<()>>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            value: None,
            retry_at: None,
            loading: Arc::default(),
        }
    }
}

impl<T> DiscoverCache<T> {
    pub(crate) fn new(policy: CachePolicy, clock: Clock) -> Self {
        Self {
            policy,
            clock,
            slots: Mutex::default(),
        }
    }

    /// Datos de menos de `stale_for`, sin llamar nunca al origen ni esperar a una recarga.
    pub(crate) fn peek(&self, key: &str) -> Option<Cached<T>> {
        let now = (self.clock)();
        let slots = self.slots.lock().expect("lock de caché de descubrimiento");
        self.usable(slots.get(key)?, now)
    }

    /// Datos frescos, o una recarga única con `load`; si falla, los anteriores con `stale`.
    pub(crate) async fn get_or_load<F, Fut>(
        &self,
        key: &str,
        load: F,
    ) -> Result<Cached<T>, Unavailable>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, LoadError>>,
    {
        let deadline = Instant::now() + self.policy.budget;
        let loading = match self.turn(key) {
            Turn::Served(served) => return served,
            Turn::Load(loading) => loading,
        };
        let Ok(_guard) = tokio::time::timeout_at(deadline, loading.lock_owned()).await else {
            return self.peek(key).ok_or(Unavailable);
        };
        // Otra petición pudo terminar la recarga mientras esta esperaba el turno.
        if let Turn::Served(served) = self.turn(key) {
            return served;
        }
        let result = tokio::time::timeout_at(deadline, load()).await;
        let now = (self.clock)();
        let mut slots = self.slots.lock().expect("lock de caché de descubrimiento");
        let slot = slots.entry(key.to_owned()).or_default();
        match result {
            Ok(Ok(value)) => {
                let data = Arc::new(value);
                slot.value = Some((data.clone(), now));
                slot.retry_at = None;
                Ok(Cached {
                    data,
                    fetched_at: now,
                    stale: false,
                })
            }
            Ok(Err(error)) => {
                slot.retry_at = Some(now + self.backoff(&error));
                self.usable(slot, now).ok_or(Unavailable)
            }
            Err(_elapsed) => {
                slot.retry_at = Some(now + delta(self.policy.failure_backoff));
                self.usable(slot, now).ok_or(Unavailable)
            }
        }
    }

    fn turn(&self, key: &str) -> Turn<T> {
        let now = (self.clock)();
        let mut slots = self.slots.lock().expect("lock de caché de descubrimiento");
        if !slots.contains_key(key) {
            self.prune(&mut slots, now);
            if slots.len() >= 500 {
                let oldest = slots
                    .iter()
                    .filter(|(_, slot)| Arc::strong_count(&slot.loading) == 1)
                    .min_by_key(|(_, slot)| slot.value.as_ref().map(|(_, time)| *time))
                    .map(|(key, _)| key.clone());
                let Some(oldest) = oldest else {
                    return Turn::Served(Err(Unavailable));
                };
                slots.remove(&oldest);
            }
        }
        let slot = slots.entry(key.to_owned()).or_default();
        if let Some(cached) = self.usable(slot, now).filter(|cached| !cached.stale) {
            return Turn::Served(Ok(cached));
        }
        if slot.retry_at.is_some_and(|retry_at| now < retry_at) {
            return Turn::Served(self.usable(slot, now).ok_or(Unavailable));
        }
        Turn::Load(slot.loading.clone())
    }

    fn usable(&self, slot: &Slot<T>, now: DateTime<Utc>) -> Option<Cached<T>> {
        let (data, fetched_at) = slot.value.as_ref()?;
        let age = now - *fetched_at;
        (age < delta(self.policy.stale_for)).then(|| Cached {
            data: data.clone(),
            fetched_at: *fetched_at,
            stale: age >= delta(self.policy.fresh_for),
        })
    }

    fn backoff(&self, error: &LoadError) -> TimeDelta {
        let wait = match error {
            LoadError::RateLimited(Some(retry_after)) => (*retry_after)
                .min(self.policy.max_retry_after)
                .max(self.policy.failure_backoff),
            LoadError::RateLimited(None) | LoadError::Failed => self.policy.failure_backoff,
        };
        delta(wait)
    }

    /// Las claves incluyen la temporada o el periodo, así que las antiguas dejan de pedirse.
    fn prune(&self, slots: &mut HashMap<String, Slot<T>>, now: DateTime<Utc>) {
        slots.retain(|_, slot| {
            Arc::strong_count(&slot.loading) > 1
                || slot.retry_at.is_some_and(|retry_at| now < retry_at)
                || self.usable(slot, now).is_some()
        });
    }
}

/// Lo que toca hacer con una petición: servirla sin llamar al origen o recargar la clave.
enum Turn<T> {
    Served(Result<Cached<T>, Unavailable>),
    Load(Arc<tokio::sync::Mutex<()>>),
}

fn delta(duration: Duration) -> TimeDelta {
    TimeDelta::from_std(duration).unwrap_or(TimeDelta::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures_util::future::join_all;

    use super::*;

    struct TestClock(Arc<Mutex<DateTime<Utc>>>);

    impl TestClock {
        fn start() -> (Self, Clock) {
            let now = Arc::new(Mutex::new("2026-12-17T10:00:00Z".parse().unwrap()));
            let shared = now.clone();
            (Self(now), Arc::new(move || *shared.lock().unwrap()))
        }

        fn advance(&self, seconds: i64) {
            *self.0.lock().unwrap() += TimeDelta::seconds(seconds);
        }

        fn now(&self) -> DateTime<Utc> {
            *self.0.lock().unwrap()
        }
    }

    fn cache() -> (DiscoverCache<u32>, TestClock) {
        let (clock, shared) = TestClock::start();
        (DiscoverCache::new(CachePolicy::default(), shared), clock)
    }

    async fn load(
        cache: &DiscoverCache<u32>,
        calls: &AtomicUsize,
        result: Result<u32, LoadError>,
    ) -> Result<Cached<u32>, Unavailable> {
        cache
            .get_or_load("key", || async {
                calls.fetch_add(1, Ordering::SeqCst);
                result
            })
            .await
    }

    #[tokio::test]
    async fn serves_fresh_data_without_calling_the_origin_again() {
        let (cache, clock) = cache();
        let calls = AtomicUsize::new(0);
        let first = load(&cache, &calls, Ok(1)).await.unwrap();
        assert_eq!((*first.data, first.stale), (1, false));
        assert_eq!(first.fetched_at, clock.now());
        clock.advance(3 * 3600 - 1);
        let second = load(&cache, &calls, Ok(2)).await.unwrap();
        assert_eq!((*second.data, second.stale), (1, false));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_load() {
        let (cache, _clock) = cache();
        let calls = AtomicUsize::new(0);
        let requests = (0..10).map(|_| {
            cache.get_or_load("key", || async {
                calls.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(50)).await;
                Ok(7)
            })
        });
        let results = join_all(requests).await;
        assert!(
            results
                .iter()
                .all(|result| *result.as_ref().unwrap().data == 7)
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn reloads_after_three_hours() {
        let (cache, clock) = cache();
        let calls = AtomicUsize::new(0);
        load(&cache, &calls, Ok(1)).await.unwrap();
        clock.advance(3 * 3600 + 1);
        let reloaded = load(&cache, &calls, Ok(2)).await.unwrap();
        assert_eq!((*reloaded.data, reloaded.stale), (2, false));
        assert_eq!(reloaded.fetched_at, clock.now());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn failed_reload_serves_previous_data_for_24_hours() {
        let (cache, clock) = cache();
        let calls = AtomicUsize::new(0);
        let first = load(&cache, &calls, Ok(1)).await.unwrap();
        clock.advance(4 * 3600);
        let stale = load(&cache, &calls, Err(LoadError::Failed)).await.unwrap();
        assert_eq!((*stale.data, stale.stale), (1, true));
        assert_eq!(stale.fetched_at, first.fetched_at);

        clock.advance(20 * 3600 + 1);
        assert_eq!(
            load(&cache, &calls, Err(LoadError::Failed)).await.err(),
            Some(Unavailable)
        );
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn failed_load_without_data_is_unavailable() {
        let (cache, _clock) = cache();
        let calls = AtomicUsize::new(0);
        assert_eq!(
            load(&cache, &calls, Err(LoadError::Failed)).await.err(),
            Some(Unavailable)
        );
    }

    #[tokio::test]
    async fn waits_60_seconds_after_a_failure() {
        let (cache, clock) = cache();
        let calls = AtomicUsize::new(0);
        assert!(load(&cache, &calls, Err(LoadError::Failed)).await.is_err());
        clock.advance(59);
        assert!(load(&cache, &calls, Ok(1)).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        clock.advance(1);
        assert_eq!(*load(&cache, &calls, Ok(1)).await.unwrap().data, 1);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn backoff_after_failure_still_serves_previous_data() {
        let (cache, clock) = cache();
        let calls = AtomicUsize::new(0);
        load(&cache, &calls, Ok(1)).await.unwrap();
        clock.advance(3 * 3600 + 1);
        assert!(
            load(&cache, &calls, Err(LoadError::Failed))
                .await
                .unwrap()
                .stale
        );
        clock.advance(30);
        let served = load(&cache, &calls, Ok(2)).await.unwrap();
        assert_eq!((*served.data, served.stale), (1, true));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn rate_limit_waits_for_retry_after_capped_at_600_seconds() {
        let (cache, clock) = cache();
        let calls = AtomicUsize::new(0);
        let limited = Err(LoadError::RateLimited(Some(Duration::from_secs(120))));
        assert!(load(&cache, &calls, limited).await.is_err());
        clock.advance(119);
        assert!(load(&cache, &calls, Ok(1)).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        clock.advance(1);
        assert!(load(&cache, &calls, Ok(1)).await.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        let (cache, clock) = self::cache();
        let calls = AtomicUsize::new(0);
        let limited = Err(LoadError::RateLimited(Some(Duration::from_secs(86_400))));
        assert!(load(&cache, &calls, limited).await.is_err());
        clock.advance(599);
        assert!(load(&cache, &calls, Ok(1)).await.is_err());
        clock.advance(1);
        assert!(load(&cache, &calls, Ok(1)).await.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn rate_limit_without_or_with_short_retry_after_waits_the_normal_backoff() {
        for retry_after in [None, Some(Duration::from_secs(5))] {
            let (cache, clock) = cache();
            let calls = AtomicUsize::new(0);
            let limited = Err(LoadError::RateLimited(retry_after));
            assert!(load(&cache, &calls, limited).await.is_err());
            clock.advance(59);
            assert!(load(&cache, &calls, Ok(1)).await.is_err());
            clock.advance(1);
            assert!(load(&cache, &calls, Ok(1)).await.is_ok());
            assert_eq!(calls.load(Ordering::SeqCst), 2);
        }
    }

    #[tokio::test]
    async fn slow_origin_ends_within_the_budget() {
        let (clock, shared) = TestClock::start();
        let policy = CachePolicy {
            budget: Duration::from_millis(100),
            ..CachePolicy::default()
        };
        let cache = DiscoverCache::new(policy, shared);
        let hang = || std::future::pending::<Result<u32, LoadError>>();
        let started = std::time::Instant::now();
        assert_eq!(
            cache.get_or_load("key", hang).await.err(),
            Some(Unavailable)
        );
        assert!(started.elapsed() < Duration::from_secs(2));

        clock.advance(60);
        cache.get_or_load("key", || async { Ok(1) }).await.unwrap();
        clock.advance(3 * 3600 + 1);
        let started = std::time::Instant::now();
        let stale = cache.get_or_load("key", hang).await.unwrap();
        assert_eq!((*stale.data, stale.stale), (1, true));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn waiter_shares_the_failure_of_the_running_load() {
        let (_clock, shared) = TestClock::start();
        let policy = CachePolicy {
            budget: Duration::from_millis(100),
            ..CachePolicy::default()
        };
        let cache = DiscoverCache::<u32>::new(policy, shared);
        let started = std::time::Instant::now();
        let slow = cache.get_or_load("key", || async {
            tokio::time::sleep(Duration::from_millis(80)).await;
            Err(LoadError::Failed)
        });
        let waiter = async {
            tokio::time::sleep(Duration::from_millis(40)).await;
            cache.get_or_load("key", || async { Ok(1) }).await
        };
        let (slow, waiter) = tokio::join!(slow, waiter);
        assert!(slow.is_err());
        // La segunda petición espera a la primera y respeta su fallo: no llama al origen.
        assert!(waiter.is_err());
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn peek_never_loads_and_ignores_data_older_than_24_hours() {
        let (cache, clock) = cache();
        assert!(cache.peek("key").is_none());
        let calls = AtomicUsize::new(0);
        load(&cache, &calls, Ok(1)).await.unwrap();
        let fresh = cache.peek("key").unwrap();
        assert_eq!((*fresh.data, fresh.stale), (1, false));
        clock.advance(3 * 3600 + 1);
        assert!(cache.peek("key").unwrap().stale);
        clock.advance(21 * 3600);
        assert!(cache.peek("key").is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn peek_does_not_wait_for_a_running_load() {
        let (_clock, shared) = TestClock::start();
        let cache = DiscoverCache::<u32>::new(CachePolicy::default(), shared);
        let loading = cache.get_or_load("key", || async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            Ok(1)
        });
        let peek = async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let started = std::time::Instant::now();
            let value = cache.peek("key");
            (value.is_none(), started.elapsed())
        };
        let (_, (empty, elapsed)) = tokio::join!(loading, peek);
        assert!(empty);
        assert!(elapsed < Duration::from_millis(50));
    }

    #[tokio::test]
    async fn capacity_preserves_running_loads() {
        let (cache, _) = cache();
        let Turn::Load(loading) = cache.turn("pending") else {
            panic!()
        };
        for i in 0..510 {
            cache
                .get_or_load(&i.to_string(), || async { Ok(i) })
                .await
                .unwrap();
        }
        let slots = cache.slots.lock().unwrap();
        assert_eq!(slots.len(), 500);
        assert!(Arc::ptr_eq(&slots["pending"].loading, &loading));
    }

    #[tokio::test]
    async fn keys_are_independent() {
        let (cache, _clock) = cache();
        cache.get_or_load("a", || async { Ok(1) }).await.unwrap();
        assert!(
            cache
                .get_or_load("b", || async { Err(LoadError::Failed) })
                .await
                .is_err()
        );
        assert_eq!(*cache.peek("a").unwrap().data, 1);
    }
}
