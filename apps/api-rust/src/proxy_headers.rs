//! Cabeceras de proxy según ProxyHeadersMiddleware de Uvicorn 0.49.

use std::{
    borrow::Cow,
    collections::HashSet,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::Arc,
};

use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue},
    middleware::{self, Next},
    response::Response,
};
use ipnet::IpNet;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ClientHost(String);

impl From<IpAddr> for ClientHost {
    fn from(ip: IpAddr) -> Self {
        Self(ip.to_string())
    }
}

impl ClientHost {
    /// Clave para los límites que van por cuenta y no por dirección.
    pub(crate) fn account(user: uuid::Uuid) -> Self {
        Self(user.to_string())
    }

    /// Con qué se cuentan los intentos de un cliente. Una conexión IPv6 dispone como mínimo
    /// de una red /64 entera, así que contar por dirección le daría intentos sin fin.
    pub(crate) fn rate_key(&self) -> Self {
        match self.0.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
            Ok(IpAddr::V6(ip)) => {
                let network = u128::from(ip) & (u128::MAX << 64);
                Self(format!("{}/64", Ipv6Addr::from(network)))
            }
            Ok(ip) => ip.into(),
            Err(_) => self.clone(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ForwardedScheme(pub(crate) &'static str);

struct TrustedProxies {
    all: bool,
    hosts: HashSet<IpAddr>,
    literals: HashSet<String>,
    networks: Vec<IpNet>,
}

impl TrustedProxies {
    fn new(value: &str) -> Self {
        let mut trusted = Self {
            all: value == "*",
            hosts: HashSet::new(),
            literals: HashSet::new(),
            networks: Vec::new(),
        };
        for host in value
            .split(',')
            .map(str::trim)
            .filter(|host| !host.is_empty())
        {
            match host.parse::<IpNet>() {
                Ok(network) if network.addr() == network.network() => {
                    trusted.networks.push(network);
                }
                _ => {
                    if let Ok(ip) = host.parse::<IpAddr>() {
                        trusted.hosts.insert(ip);
                    } else {
                        trusted.literals.insert(host.to_owned());
                    }
                }
            }
        }
        trusted
    }

    fn contains_ip(&self, ip: IpAddr) -> bool {
        self.all || self.hosts.contains(&ip) || self.networks.iter().any(|net| net.contains(&ip))
    }

    fn client(&self, peer: IpAddr, headers: &HeaderMap) -> ClientHost {
        if !self.contains_ip(peer) {
            return peer.into();
        }

        let values = headers.get_all("x-forwarded-for");
        if self.all {
            let first = values.iter().next().map(header_text);
            return first.as_deref().map_or_else(
                || peer.into(),
                |value| {
                    client_host(
                        forwarded_host(value.split(',').next().unwrap_or("").trim()),
                        peer,
                    )
                },
            );
        }
        let mut first = None;
        for value in values.iter().rev() {
            for value in header_text(value).rsplit(',').map(str::trim) {
                let host = forwarded_host(value);
                if !host
                    .parse::<IpAddr>()
                    .map_or_else(|_| self.literals.contains(host), |ip| self.contains_ip(ip))
                {
                    return client_host(host, peer);
                }
                first = Some(host.to_owned());
            }
        }
        first.map_or_else(|| peer.into(), ClientHost)
    }

    fn scheme(&self, peer: IpAddr, headers: &HeaderMap) -> Option<&'static str> {
        if !self.contains_ip(peer) {
            return None;
        }
        match header_text(headers.get_all("x-forwarded-proto").iter().next_back()?).trim() {
            "http" => Some("http"),
            "https" => Some("https"),
            "ws" => Some("ws"),
            "wss" => Some("wss"),
            _ => None,
        }
    }
}

fn client_host(host: &str, peer: IpAddr) -> ClientHost {
    if host.is_empty() {
        peer.into()
    } else {
        ClientHost(host.to_owned())
    }
}

fn header_text(value: &HeaderValue) -> Cow<'_, str> {
    value.to_str().map_or_else(
        |_| {
            value
                .as_bytes()
                .iter()
                .copied()
                .map(char::from)
                .collect::<String>()
                .into()
        },
        Cow::Borrowed,
    )
}

fn forwarded_host(value: &str) -> &str {
    if let Some((host, rest)) = value
        .strip_prefix('[')
        .and_then(|host| host.split_once(']'))
    {
        if rest.is_empty() || rest.starts_with(':') {
            return host;
        }
    } else if !value.starts_with('[')
        && let Some((host, port)) = value.split_once(':')
        && integer_port(port)
    {
        return host;
    }
    value
}

fn integer_port(value: &str) -> bool {
    let value = value.trim();
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    !digits.is_empty()
        && digits
            .split('_')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

async fn apply(
    State(trusted): State<Arc<TrustedProxies>>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<SocketAddr>>() {
        let client = trusted.client(peer.ip(), request.headers());
        let scheme = trusted.scheme(peer.ip(), request.headers());
        request.extensions_mut().insert(client);
        if let Some(scheme) = scheme {
            request.extensions_mut().insert(ForwardedScheme(scheme));
        }
    }
    next.run(request).await
}

/// Interpreta las cabeceras reenviadas solo desde los pares TCP de confianza.
pub fn with_proxy_headers(router: Router, trusted: &str) -> Router {
    if trusted.is_empty() {
        return router;
    }
    router.layer(middleware::from_fn_with_state(
        Arc::new(TrustedProxies::new(trusted)),
        apply,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(trusted: &str, peer: &str, forwarded: &[&str]) -> ClientHost {
        let mut headers = HeaderMap::new();
        for value in forwarded {
            headers.append("x-forwarded-for", value.parse().unwrap());
        }
        TrustedProxies::new(trusted).client(peer.parse().unwrap(), &headers)
    }

    #[test]
    fn ignores_headers_without_a_trusted_tcp_peer() {
        for trusted in ["", "172.28.0.0/16", "172.28.0.1/16", "*, 172.28.0.0/16"] {
            assert_eq!(
                resolve(trusted, "203.0.113.5", &["198.51.100.4"]),
                ClientHost("203.0.113.5".into())
            );
        }
        assert_eq!(
            resolve("172.28.0.1/16", "172.28.0.3", &["198.51.100.4"]),
            ClientHost("172.28.0.3".into())
        );
    }

    #[test]
    fn walks_the_full_header_chain_from_the_right() {
        assert_eq!(
            resolve(
                "172.28.0.0/16, 2001:db8:1::/48",
                "172.28.0.3",
                &["spoofed, 198.51.100.4:54321", "[2001:db8:1::2]:443"]
            ),
            ClientHost("198.51.100.4".into())
        );
    }

    #[test]
    fn uses_leftmost_if_all_trusted_or_wildcard() {
        assert_eq!(
            resolve("172.28.0.0/16", "172.28.0.3", &["172.28.0.8, 172.28.0.9"]),
            ClientHost("172.28.0.8".into())
        );
        assert_eq!(
            resolve("*", "::1", &[" [2001:0db8::8]:bad , 198.51.100.5"]),
            ClientHost("2001:0db8::8".into())
        );
    }

    #[test]
    fn retains_literals_and_falls_back_on_empty_headers() {
        assert_eq!(
            resolve("::1, proxy", "::1", &["opaque:bad, proxy"]),
            ClientHost("opaque:bad".into())
        );
        for headers in [&[][..], &[""][..], &["198.51.100.5, "][..]] {
            assert_eq!(resolve("::1", "::1", headers), ClientHost("::1".into()));
        }
    }

    #[test]
    fn uses_only_the_last_valid_proto_from_a_trusted_peer() {
        let trusted = TrustedProxies::new("::1");
        let mut headers = HeaderMap::new();
        headers.append("x-forwarded-proto", "http".parse().unwrap());
        headers.append("x-forwarded-proto", " https ".parse().unwrap());
        assert_eq!(
            trusted.scheme("::1".parse().unwrap(), &headers),
            Some("https")
        );
        assert_eq!(trusted.scheme("::2".parse().unwrap(), &headers), None);
        headers.append("x-forwarded-proto", "https, http".parse().unwrap());
        assert_eq!(trusted.scheme("::1".parse().unwrap(), &headers), None);
    }
}
