//! Ventanas fijas por IP (o red /64, si es IPv6) y ruta, con la misma cuota local que slowapi.

use std::{
    collections::HashMap,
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
    Recover,
    Password,
    Activate,
    Simkl,
    Search,
    Playtime,
    ImportExecute,
    AvatarUpload,
    CoverUpload,
    Enrichment,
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
            | Route::Playtime
            | Route::ImportExecute
            | Route::AvatarUpload
            | Route::CoverUpload
            | Route::Enrichment => &self.register,
            Route::Login | Route::Google | Route::Recover | Route::Password | Route::Activate => {
                &self.login
            }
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
