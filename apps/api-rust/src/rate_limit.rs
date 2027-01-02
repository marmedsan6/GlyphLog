//! Ventanas fijas por IP (o red /64, si es IPv6) y ruta, con la misma cuota local que slowapi.

use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use regex::Regex;
use uuid::Uuid;

use crate::{error::ApiError, proxy_headers::ClientHost};

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(crate) enum Route {
    Register,
    Login,
    Google,
    Mail,
    Redeem,
    Password,
    Activate,
    Simkl,
    Search,
    Listings,
    Playtime,
    ImportExecute,
    AvatarUpload,
    CoverUpload,
    Enrichment,
    Feedback,
    Comment,
    Report,
    FriendRequest,
    ForumPost,
    ForumReply,
    ForumEdit,
    ForumVote,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Limit {
    count: u64,
    unit: u64,
    multiplier: u64,
}

impl Limit {
    fn seconds(self) -> u64 {
        self.unit * self.multiplier
    }
}

struct Window {
    started: Instant,
    hits: u64,
}

#[derive(Clone, Copy)]
struct AccountWindow {
    started: Instant,
    hits: u64,
    owner: u64,
    shared: bool,
}

struct Windows {
    entries: HashMap<(Route, ClientHost, Limit), Window>,
    last_cleanup: Instant,
}

pub(crate) struct RateLimiter {
    register: Vec<Limit>,
    login: Vec<Limit>,
    windows: Mutex<Windows>,
}

impl RateLimiter {
    pub(crate) fn new(register: &str, login: &str) -> Self {
        Self {
            register: parse_limits("RATE_LIMIT_REGISTER", register),
            login: parse_limits("RATE_LIMIT_LOGIN", login),
            windows: Mutex::new(Windows {
                entries: HashMap::new(),
                last_cleanup: Instant::now(),
            }),
        }
    }

    pub(crate) fn check(&self, route: Route, client: ClientHost) -> Result<(), ApiError> {
        self.check_at(route, &client, Instant::now())
    }

    /// Igual que `check`, pero cuenta por cuenta de usuario: cambiar de IP no da más intentos.
    pub(crate) fn check_user(&self, route: Route, user: Uuid) -> Result<(), ApiError> {
        self.check(route, ClientHost::account(user))
    }

    fn check_at(&self, route: Route, client: &ClientHost, now: Instant) -> Result<(), ApiError> {
        let limits = match route {
            // Las rutas por usuario usan un limitador propio con una sola regla.
            Route::Register
            | Route::Simkl
            | Route::Search
            | Route::Listings
            | Route::Playtime
            | Route::ImportExecute
            | Route::AvatarUpload
            | Route::CoverUpload
            | Route::Enrichment
            | Route::Comment
            | Route::Report
            | Route::FriendRequest
            | Route::Feedback
            // Cada uno tiene su propio limitador con una sola regla, como los comentarios.
            | Route::ForumPost
            | Route::ForumReply
            | Route::ForumEdit
            | Route::ForumVote => &self.register,
            Route::Login
            | Route::Mail
            | Route::Redeem
            | Route::Google
            | Route::Password
            | Route::Activate => &self.login,
        };
        let client = client.rate_key();
        let mut windows = self.windows.lock().map_err(|_| ApiError::Internal)?;
        if now.duration_since(windows.last_cleanup) >= Duration::from_secs(60) {
            windows.entries.retain(|(_, _, limit), window| {
                now.duration_since(window.started).as_secs() < limit.seconds()
            });
            windows.last_cleanup = now;
        }
        // El orden importa si hay varias reglas: slowapi se detiene en la primera que falla.
        for &limit in limits {
            let window = windows
                .entries
                .entry((route, client.clone(), limit))
                .or_insert(Window {
                    started: now,
                    hits: 0,
                });
            if now.duration_since(window.started).as_secs() >= limit.seconds() {
                *window = Window {
                    started: now,
                    hits: 0,
                };
            }
            if window.hits >= limit.count {
                return Err(ApiError::RateLimited(limit.seconds()));
            }
            window.hits += 1;
        }
        Ok(())
    }
}

/// Huecos de cada regla: unos 1,5 MB, se prueben los correos que se prueben.
const ACCOUNT_SLOTS: usize = 1 << 16;

/// Intentos de contraseña por cuenta, vengan de la IP que vengan.
///
/// La tabla es de tamaño fijo y el hueco sale de un hash con clave aleatoria del correo, así
/// que probar millones de correos ni gasta más memoria ni desaloja el contador de nadie. A
/// cambio, dos correos pueden compartir hueco (1 entre 65.536): suman sus intentos y el
/// acierto de uno no borra los del otro.
pub(crate) struct AccountLimiter {
    hasher: RandomState,
    rules: Vec<(Limit, Mutex<Vec<AccountWindow>>)>,
}

impl AccountLimiter {
    pub(crate) fn new(limits: &str) -> Self {
        let empty = AccountWindow {
            started: Instant::now(),
            hits: 0,
            owner: 0,
            shared: false,
        };
        Self {
            hasher: RandomState::new(),
            rules: parse_limits("RATE_LIMIT_LOGIN_ACCOUNT", limits)
                .into_iter()
                .map(|limit| (limit, Mutex::new(vec![empty; ACCOUNT_SLOTS])))
                .collect(),
        }
    }

    /// Cuenta el intento antes de comprobar la contraseña: contando solo al fallar, una
    /// tanda en paralelo pasaría entera. Si acierta, `succeeded` borra la cuenta.
    pub(crate) fn attempt(&self, email: &str) -> Result<(), ApiError> {
        self.attempt_at(email, Instant::now())
    }

    pub(crate) fn succeeded(&self, email: &str) -> Result<(), ApiError> {
        let (slot, owner) = self.slot(email);
        for (_, windows) in &self.rules {
            let mut windows = windows.lock().map_err(|_| ApiError::Internal)?;
            let window = &mut windows[slot];
            if window.owner == owner && !window.shared {
                window.hits = 0;
            } else {
                // Hueco compartido: solo se devuelve el intento que acaba de acertar.
                window.hits = window.hits.saturating_sub(1);
            }
        }
        Ok(())
    }

    fn attempt_at(&self, email: &str, now: Instant) -> Result<(), ApiError> {
        let (slot, owner) = self.slot(email);
        for (limit, windows) in &self.rules {
            let mut windows = windows.lock().map_err(|_| ApiError::Internal)?;
            let window = &mut windows[slot];
            if window.hits == 0 || now.duration_since(window.started).as_secs() >= limit.seconds() {
                *window = AccountWindow {
                    started: now,
                    hits: 0,
                    owner,
                    shared: false,
                };
            }
            window.shared |= window.owner != owner;
            if window.hits >= limit.count {
                let elapsed = now.duration_since(window.started).as_secs();
                return Err(ApiError::RateLimited(limit.seconds() - elapsed));
            }
            window.hits += 1;
        }
        Ok(())
    }

    /// El hueco del correo y la huella que lo distingue de otros que caigan en él.
    fn slot(&self, email: &str) -> (usize, u64) {
        let hash = self.hasher.hash_one(email);
        (hash as usize % ACCOUNT_SLOTS, hash)
    }
}

fn parse_limits(name: &str, input: &str) -> Vec<Limit> {
    let limits = input
        .split([',', ';', '|'])
        .map(parse_limit)
        .collect::<Option<Vec<_>>>();
    limits.unwrap_or_else(|| {
        // slowapi registra el error de configuración y no instala ese decorador.
        eprintln!("No se pudo configurar el límite de {name}");
        Vec::new()
    })
}

fn parse_limit(input: &str) -> Option<Limit> {
    static RULE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\A\s*([0-9]+)\s*(?:/|per)\s*([0-9]+)?\s*([a-z]+)\s*\z").unwrap()
    });
    let captures = RULE.captures(input)?;
    let count = captures[1].parse().ok()?;
    let multiplier = captures
        .get(2)
        .map_or(Some(1), |value| value.as_str().parse::<u64>().ok())?
        .max(1);
    let unit_name = captures[3].to_ascii_lowercase();
    let unit: u64 = match unit_name.strip_suffix('s').unwrap_or(&unit_name) {
        "second" => 1,
        "minute" => 60,
        "hour" => 3600,
        "day" => 86400,
        "month" => 30 * 86400,
        "year" => 360 * 86400,
        _ => return None,
    };
    unit.checked_mul(multiplier)?;
    Some(Limit {
        count,
        unit,
        multiplier,
    })
}

// Solo hacen falta las tres últimas marcas. Si la tabla se llena, se exige la prueba
// para correos nuevos en vez de desalojar contadores vigentes.
#[derive(Default)]
pub(crate) struct CaptchaFailures(Mutex<HashMap<String, std::collections::VecDeque<Instant>>>);

impl CaptchaFailures {
    pub(crate) fn required(&self, email: &str, failed: bool) -> Result<bool, ApiError> {
        let mut table = self.0.lock().map_err(|_| ApiError::Internal)?;
        let now = Instant::now();
        let recent = |t: &Instant| now.duration_since(*t) < Duration::from_secs(900);
        if !table.contains_key(email) && table.len() >= ACCOUNT_SLOTS {
            table.retain(|_, q| q.back().is_some_and(recent));
            if table.len() >= ACCOUNT_SLOTS {
                return Ok(true);
            }
        }
        if !failed && !table.contains_key(email) {
            return Ok(false);
        }
        let q = table.entry(email.to_owned()).or_default();
        q.retain(recent);
        if failed {
            if q.len() == 3 {
                q.pop_front();
            }
            q.push_back(now);
        }
        Ok(q.len() == 3)
    }
    pub(crate) fn reset(&self, email: &str) -> Result<(), ApiError> {
        self.0.lock().map_err(|_| ApiError::Internal)?.remove(email);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn isolates_routes_and_ips_and_resets_fixed_windows() {
        let limiter = RateLimiter::new("3/minute", "1 per 2 seconds; 2/minute");
        let ip = &ClientHost::from("127.0.0.1".parse::<IpAddr>().unwrap());
        let other_ip = &ClientHost::from("::1".parse::<IpAddr>().unwrap());
        let start = Instant::now();
        assert!(limiter.check_at(Route::Login, ip, start).is_ok());
        assert!(matches!(
            limiter.check_at(Route::Login, ip, start),
            Err(ApiError::RateLimited(2))
        ));
        assert!(limiter.check_at(Route::Google, ip, start).is_ok());
        assert!(limiter.check_at(Route::Login, other_ip, start).is_ok());
        assert!(
            limiter
                .check_at(Route::Login, ip, start + Duration::from_secs(2))
                .is_ok()
        );
        assert!(matches!(
            limiter.check_at(Route::Login, ip, start + Duration::from_secs(4)),
            Err(ApiError::RateLimited(60))
        ));
    }

    #[test]
    fn frena_una_cuenta_solo_durante_la_ventana_y_un_acierto_la_reinicia() {
        let limiter = AccountLimiter::new("2/15 minutes");
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(limiter.attempt_at("a@example.com", start).is_ok());
        assert!(limiter.attempt_at("a@example.com", start).is_ok());
        assert!(matches!(
            limiter.attempt_at("a@example.com", at(60)),
            Err(ApiError::RateLimited(840))
        ));
        // Insistir mientras está frenada no alarga la espera.
        assert!(limiter.attempt_at("a@example.com", at(900)).is_ok());
        assert!(limiter.attempt_at("a@example.com", at(900)).is_ok());
        limiter.succeeded("a@example.com").unwrap();
        assert!(limiter.attempt_at("a@example.com", at(901)).is_ok());
    }

    #[test]
    fn probar_muchos_correos_no_libera_la_cuenta_atacada() {
        let limiter = AccountLimiter::new("2/minute");
        let now = Instant::now();
        assert!(limiter.attempt_at("victima@example.com", now).is_ok());
        assert!(limiter.attempt_at("victima@example.com", now).is_ok());
        for index in 0..200_000 {
            let _ = limiter.attempt_at(&format!("{index}@example.com"), now);
        }
        assert!(limiter.attempt_at("victima@example.com", now).is_err());
        assert_eq!(limiter.rules[0].1.lock().unwrap().len(), ACCOUNT_SLOTS);
    }

    #[test]
    fn el_acierto_de_otra_cuenta_en_el_mismo_hueco_no_borra_los_fallos() {
        let limiter = AccountLimiter::new("3/minute");
        let now = Instant::now();
        let victim = "victima@example.com";
        let neighbour = (0..)
            .map(|index| format!("{index}@example.com"))
            .find(|email| limiter.slot(email).0 == limiter.slot(victim).0)
            .unwrap();
        assert!(limiter.attempt_at(victim, now).is_ok());
        assert!(limiter.attempt_at(victim, now).is_ok());
        assert!(limiter.attempt_at(&neighbour, now).is_ok());
        limiter.succeeded(&neighbour).unwrap();
        // Quedan los dos fallos de la víctima: solo cabe un intento más.
        assert!(limiter.attempt_at(victim, now).is_ok());
        assert!(limiter.attempt_at(victim, now).is_err());
    }

    #[test]
    fn counts_an_ipv6_network_as_one_client() {
        let limiter = RateLimiter::new("3/minute", "2/minute");
        let now = Instant::now();
        let check = |ip: &str| {
            let client = ClientHost::from(ip.parse::<IpAddr>().unwrap());
            limiter.check_at(Route::Login, &client, now).is_ok()
        };
        assert!(check("2001:db8:1:1::1"));
        assert!(check("2001:db8:1:1:ffff::2"));
        assert!(!check("2001:db8:1:1::3"));
        assert!(check("2001:db8:1:2::1"));
        // Una IPv4 escrita como IPv6 sigue siendo esa IPv4, no una red compartida.
        assert!(check("::ffff:192.0.2.1"));
        assert!(check("192.0.2.1"));
        assert!(!check("::ffff:192.0.2.1"));
        assert!(check("::ffff:192.0.2.2"));
    }
}
