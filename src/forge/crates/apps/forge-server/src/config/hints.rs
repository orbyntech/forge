//! Start-up hints: combinations that work but are probably not what the
//! operator meant, logged as warnings (never refused).

use std::net::SocketAddr;

use super::{ServerConfig, is_loopback_url};

/// A configuration worth a warning at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigHint {
    /// `public_url` is HTTPS but `cookie_secure = false`: session cookies
    /// lack the Secure flag unless a trusted proxy reports HTTPS.
    HttpsWithoutSecureCookies,
    /// Forge listens on loopback and is published on an HTTPS name, so a
    /// proxy on this machine fronts it, but no proxy is trusted.
    LocalProxyNotTrusted,
}

impl ConfigHint {
    /// What to tell the operator.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::HttpsWithoutSecureCookies => {
                "public_url is https:// but cookie_secure = false: session cookies are sent without the Secure flag \
                 unless a trusted proxy reports HTTPS. Set cookie_secure = true in forge.toml"
            }
            Self::LocalProxyNotTrusted => {
                "Forge listens on loopback and public_url is an https:// name, so a reverse proxy on this machine likely \
                 fronts it, but [security] trusted_proxies is empty: every client looks like 127.0.0.1 and HTTPS is not \
                 seen. Add trusted_proxies = [\"127.0.0.1\"] under [security]"
            }
        }
    }
}

/// The hints for these settings. Pure, so it is tested without a server.
#[must_use]
pub fn config_hints(
    public_url: Option<&str>,
    cookie_secure: bool,
    trusted_proxies: &[String],
    api_listen: SocketAddr,
) -> Vec<ConfigHint> {
    let mut hints = Vec::new();
    let https = public_url.filter(|u| u.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")));

    if https.is_some() && !cookie_secure {
        hints.push(ConfigHint::HttpsWithoutSecureCookies);
    }

    if let Some(u) = https
        && trusted_proxies.is_empty()
        && api_listen.ip().is_loopback()
        && !is_loopback_url(u)
    {
        hints.push(ConfigHint::LocalProxyNotTrusted);
    }

    hints
}

impl ServerConfig {
    /// [`config_hints`] for this configuration.
    #[must_use]
    pub fn hints(&self) -> Vec<ConfigHint> {
        config_hints(self.public_url.as_deref(), self.cookie_secure, &self.security.trusted_proxies, self.api_listen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listen(s: &str) -> SocketAddr {
        s.parse().unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn hints_name_the_likely_mistakes() {
        let local = listen("127.0.0.1:3880");
        let any = listen("0.0.0.0:3880");
        let proxies = vec!["127.0.0.1".to_owned()];
        let url = Some("https://forge.example.com");

        assert_eq!(
            config_hints(url, false, &[], local),
            vec![ConfigHint::HttpsWithoutSecureCookies, ConfigHint::LocalProxyNotTrusted]
        );
        assert_eq!(
            config_hints(Some("HTTPS://forge.example.com"), true, &[], local),
            vec![ConfigHint::LocalProxyNotTrusted]
        );
        assert!(config_hints(url, true, &proxies, local).is_empty(), "the installer's proxy setup");
        assert!(config_hints(url, true, &[], any).is_empty(), "listening everywhere: no local proxy implied");
        assert!(config_hints(Some("https://localhost:8443"), true, &[], local).is_empty(), "a loopback URL");
        assert!(config_hints(Some("http://192.0.2.10:3880"), false, &[], local).is_empty(), "plain HTTP");
        assert!(config_hints(None, false, &[], local).is_empty(), "no public_url");
    }
}
