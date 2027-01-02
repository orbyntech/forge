//! Signing in to a container registry from the server, as `docker login`
//! does: `GET https://<host>/v2/` and, when the registry asks, Basic auth
//! there or a token from the realm it names. The adapter behind
//! [`RegistryLogin`] for `POST /registries/{id}/test`.
//!
//! The secret goes only to the registry itself or to a token service on the
//! same domain (`auth.docker.io` for Docker Hub, `gitlab.com` for
//! `registry.gitlab.com`), over HTTPS, without following redirects. Messages
//! carry status codes and host names, never the secret.
//!
//! Server-side request forgery: every host is resolved first and refused
//! when any of its addresses is loopback, link-local (including the cloud
//! metadata range 169.254.0.0/16 and fe80::/10), unspecified, broadcast or
//! multicast. Private ranges stay allowed: internal registries are normal.
//! The connection is pinned to the checked address, so a second DNS answer
//! (rebinding) cannot move it. Connection and TLS failures read as one
//! "could not be reached"; the detail goes to a debug log only.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use forge_core::registries::{DOCKER_HUB, PullCheck, RegistryCheckStatus, RegistryLogin, RegistryLoginSecret};
use reqwest::StatusCode;

use forge_registry::token_url;

mod pull;

/// How long one sign-in check may take, request by request.
const TIMEOUT: Duration = Duration::from_secs(15);

/// [`RegistryLogin`] over HTTPS, one client per host pinned to the
/// address checked for it.
#[derive(Debug, Default)]
pub struct HttpRegistryLogin;

impl HttpRegistryLogin {
    /// The sign-in checker.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

/// Why a check stops before sending anything.
type Stop = (RegistryCheckStatus, String);

/// Whether Forge never connects to `ip` on a user's behalf: loopback,
/// link-local (169.254.0.0/16 holds cloud metadata services; fe80::/10),
/// unspecified, "this network" (0.0.0.0/8), broadcast and multicast. An
/// IPv4-mapped IPv6 address is judged as its IPv4 address.
#[must_use]
pub fn forbidden_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            a.is_loopback()
                || a.is_link_local()
                || a.is_unspecified()
                || a.is_broadcast()
                || a.is_multicast()
                || a.octets()[0] == 0
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => forbidden_address(IpAddr::V4(v4)),
            None => a.is_loopback() || a.is_unspecified() || a.is_multicast() || (a.segments()[0] & 0xffc0) == 0xfe80,
        },
    }
}

/// The address to connect to: the first of `addrs`, refused when there is
/// none or when any of them is forbidden (a name that also points inward is
/// refused as a whole, whichever answer would be used).
fn checked(host: &str, addrs: &[SocketAddr]) -> Result<SocketAddr, Stop> {
    if addrs.iter().any(|a| forbidden_address(a.ip())) {
        return Err((
            RegistryCheckStatus::Error,
            format!(
                "{host} resolves to a loopback, link-local, metadata or multicast address; Forge does not connect there"
            ),
        ));
    }

    addrs.first().copied().ok_or_else(|| (RegistryCheckStatus::Unreachable, format!("{host} could not be reached")))
}

/// A client for `name:port` that connects only to the address checked now,
/// with a short timeout and no redirects.
async fn pinned(name: &str, port: u16) -> Result<reqwest::Client, Stop> {
    let unreachable = || (RegistryCheckStatus::Unreachable, format!("{name} could not be reached"));
    let found = tokio::time::timeout(TIMEOUT, tokio::net::lookup_host((name, port))).await;

    let addrs: Vec<SocketAddr> = match found {
        Ok(Ok(it)) => it.collect(),
        Ok(Err(e)) => {
            tracing::debug!(host = name, error = %e, "registry host did not resolve");
            return Err(unreachable());
        }
        Err(_) => return Err(unreachable()),
    };

    let addr = checked(name, &addrs)?;

    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .resolve(name, addr)
        .build()
        .map_err(|e| {
            tracing::error!(error = %e, "no HTTP client for registry sign-in checks");
            (RegistryCheckStatus::Error, "the server has no HTTP client for registry checks".to_owned())
        })
}

/// The name and port of `host[:port]` (HTTPS default 443).
fn name_port(host: &str) -> (&str, u16) {
    match host.rsplit_once(':') {
        Some((n, p)) => (n, p.parse().unwrap_or(443)),
        None => (host, 443),
    }
}

/// The host the registry API answers on.
fn api_host(host: &str) -> &str {
    if host == DOCKER_HUB { "registry-1.docker.io" } else { host }
}

/// Whether one host is the other or a subdomain of it.
fn same_domain(a: &str, b: &str) -> bool {
    a == b || a.ends_with(&format!(".{b}")) || b.ends_with(&format!(".{a}"))
}

/// Whether the token `realm` may receive the credential of `host`.
fn realm_trusted(host: &str, realm: &str) -> bool {
    let Ok(u) = url::Url::parse(realm) else { return false };
    let Some(h) = u.host_str() else { return false };
    let bare = |s: &str| s.split(':').next().unwrap_or(s).to_owned();

    u.scheme() == "https" && (same_domain(h, &bare(host)) || same_domain(h, &bare(api_host(host))))
}

/// What an answer to a request carrying the credential means.
fn verdict(status: StatusCode, host: &str) -> (RegistryCheckStatus, String) {
    if status.is_success() {
        (RegistryCheckStatus::Ok, format!("{host} accepted the credential"))
    } else if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        (RegistryCheckStatus::Unauthorized, format!("{host} refused the user name or the password/token ({status})"))
    } else {
        (RegistryCheckStatus::Error, format!("{host} answered {status}"))
    }
}

/// A connection, TLS or timeout failure: one message for all, the detail in
/// a debug log (the URL carries no secret).
fn unreachable(host: &str, e: &reqwest::Error) -> (RegistryCheckStatus, String) {
    tracing::debug!(host, error = %e, "registry sign-in check could not connect");

    (RegistryCheckStatus::Unreachable, format!("{host} could not be reached"))
}

/// Asks the token service `realm` that `host` named, as `username`. It gets
/// its own client, pinned to its own checked address.
async fn ask_token(host: &str, realm: &str, username: &str, secret: &str) -> Result<reqwest::Response, Stop> {
    if !realm_trusted(host, realm) {
        return Err((
            RegistryCheckStatus::Error,
            format!("{host} names a token service on another domain; the credential was not sent there"),
        ));
    }

    let Some((name, port)) =
        url::Url::parse(realm).ok().and_then(|u| Some((u.host_str()?.to_owned(), u.port_or_known_default()?)))
    else {
        return Err((RegistryCheckStatus::Error, format!("{host} named a token service Forge cannot read")));
    };

    let http = pinned(&name, port).await?;

    http.get(realm).basic_auth(username, Some(secret)).send().await.map_err(|e| unreachable(host, &e))
}

#[async_trait::async_trait]
impl RegistryLogin for HttpRegistryLogin {
    async fn login(&self, host: &str, username: &str, secret: &str) -> (RegistryCheckStatus, String) {
        let (name, port) = name_port(api_host(host));
        let http = match pinned(name, port).await {
            Ok(c) => c,
            Err(stop) => return stop,
        };

        let url = format!("https://{}/v2/", api_host(host));
        let first = match http.get(&url).send().await {
            Ok(r) => r,
            Err(e) => return unreachable(host, &e),
        };

        if first.status().is_success() {
            return (RegistryCheckStatus::Ok, format!("{host} answered without asking for credentials"));
        }

        if first.status() != StatusCode::UNAUTHORIZED {
            return (RegistryCheckStatus::Error, format!("{host} answered {} on /v2/", first.status()));
        }

        let challenge = first.headers().get(reqwest::header::WWW_AUTHENTICATE).and_then(|v| v.to_str().ok());

        // Basic: the registry checks the credential itself.
        if challenge.is_some_and(|c| c.trim_start().to_ascii_lowercase().starts_with("basic")) {
            return match http.get(&url).basic_auth(username, Some(secret)).send().await {
                Ok(r) => verdict(r.status(), host),
                Err(e) => unreachable(host, &e),
            };
        }

        // Bearer: the token service named by the registry checks it. Without
        // a challenge there is no token service to ask.
        let Some(realm) = challenge.and_then(token_url) else {
            return (RegistryCheckStatus::Error, format!("{host} asked for credentials it did not describe"));
        };

        match ask_token(host, &realm, username, secret).await {
            Ok(r) => verdict(r.status(), host),
            Err(stop) => stop,
        }
    }

    async fn pull(&self, image: &str, login: &RegistryLoginSecret) -> PullCheck {
        pull::check(image, login).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_go_only_to_the_registry_domain() {
        assert!(realm_trusted("ghcr.io", "https://ghcr.io/token?service=ghcr.io"));
        assert!(realm_trusted("docker.io", "https://auth.docker.io/token"));
        assert!(realm_trusted("registry.gitlab.com", "https://gitlab.com/jwt/auth"));
        assert!(realm_trusted("registry.example.com:5000", "https://registry.example.com:5000/auth"));
        assert!(!realm_trusted("ghcr.io", "https://evil.example/token"));
        assert!(!realm_trusted("ghcr.io", "http://ghcr.io/token"), "plain HTTP");
        assert!(!realm_trusted("ghcr.io", "https://notghcr.io/token"));
    }

    #[test]
    fn inward_addresses_are_refused_and_private_ones_allowed() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap_or_else(|e| panic!("{s}: {e}"));

        for bad in [
            "127.0.0.1",
            "127.8.9.10",
            "169.254.169.254",
            "169.254.0.1",
            "0.0.0.0",
            "0.1.2.3",
            "255.255.255.255",
            "224.0.0.1",
            "::1",
            "::",
            "fe80::1",
            "febf::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            assert!(forbidden_address(ip(bad)), "{bad} must be refused");
        }

        for ok in ["10.0.0.5", "172.16.3.4", "192.168.1.10", "192.0.2.7", "fd00::1", "2001:db8::1", "::ffff:10.0.0.1"] {
            assert!(!forbidden_address(ip(ok)), "{ok} must stay allowed");
        }
    }

    #[test]
    fn a_name_with_any_inward_answer_is_refused() {
        let a = |s: &str| s.parse::<SocketAddr>().unwrap_or_else(|e| panic!("{s}: {e}"));
        assert_eq!(checked("r", &[a("192.0.2.7:443")]).ok(), Some(a("192.0.2.7:443")));
        assert!(checked("r", &[a("192.0.2.7:443"), a("127.0.0.1:443")]).is_err(), "rebinding to loopback");
        assert!(checked("r", &[]).is_err());
        assert_eq!(name_port("registry.example.com:5000"), ("registry.example.com", 5000));
        assert_eq!(name_port("ghcr.io"), ("ghcr.io", 443));
    }

    #[tokio::test]
    async fn loopback_and_metadata_hosts_are_never_contacted() {
        for host in ["127.0.0.1", "169.254.169.254", "localhost:5000"] {
            let (status, message) = HttpRegistryLogin::new().login(host, "u", "secret-value").await;
            assert_eq!(status, RegistryCheckStatus::Error, "{host}: {message}");
            assert!(message.contains("does not connect"), "{host}: {message}");
            assert!(!message.contains("secret-value"));
        }
    }

    #[test]
    fn answers_map_to_statuses() {
        assert_eq!(verdict(StatusCode::OK, "h").0, RegistryCheckStatus::Ok);
        assert_eq!(verdict(StatusCode::UNAUTHORIZED, "h").0, RegistryCheckStatus::Unauthorized);
        assert_eq!(verdict(StatusCode::FORBIDDEN, "h").0, RegistryCheckStatus::Unauthorized);
        assert_eq!(verdict(StatusCode::BAD_GATEWAY, "h").0, RegistryCheckStatus::Error);
        assert_eq!(api_host("docker.io"), "registry-1.docker.io");
    }
}
