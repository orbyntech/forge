//! Basic authentication, hotlink protection and IP access.

use serde::{Deserialize, Serialize};

use super::*;

/// A user of the endpoint's basic authentication. Forge stores only the
/// SHA-512 crypt hash; `password` is accepted on input and never serialized.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BasicAuthUser {
    pub user: String,
    /// `$6$<salt>$<hash>` (crypt SHA-512), set by the control plane.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hash: String,
    /// A new password (input only).
    #[serde(default, skip_serializing)]
    pub password: Option<String>,
}

impl std::fmt::Debug for BasicAuthUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BasicAuthUser").field("user", &self.user).finish_non_exhaustive()
    }
}

/// Whether `h` is a crypt SHA-512 hash (`$6$[rounds=N$]salt$hash`).
#[must_use]
pub fn valid_crypt_hash(h: &str) -> bool {
    let b64 = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'/');
    let Some(rest) = h.strip_prefix("$6$") else { return false };
    let rest = match rest.strip_prefix("rounds=") {
        Some(r) => match r.split_once('$') {
            Some((n, tail)) if n.parse::<u32>().is_ok_and(|n| (1000..=999_999_999).contains(&n)) => tail,
            _ => return false,
        },
        None => rest,
    };

    rest.split_once('$')
        .is_some_and(|(salt, hash)| (1..=16).contains(&salt.len()) && b64(salt) && hash.len() == 86 && b64(hash))
}

/// Basic authentication on an endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BasicAuth {
    #[serde(default = "realm")]
    pub realm: String,
    pub users: Vec<BasicAuthUser>,
}

pub(crate) fn realm() -> String {
    "Restricted".into()
}

/// Hotlink protection: these file types load only from the listed referers
/// (and the endpoint's own domains).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hotlink {
    #[serde(default)]
    pub referers: Vec<String>,
    pub extensions: Vec<String>,
}

/// Who may reach the endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AccessSpec {
    /// Addresses or CIDRs refused first.
    #[serde(default)]
    pub deny: Vec<String>,
    /// When not empty, only these addresses or CIDRs are served. On input,
    /// `private` stands for [`PRIVATE_RANGES`].
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basic_auth: Option<BasicAuth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotlink: Option<Hotlink>,
}

/// The word an allow list may hold for [`PRIVATE_RANGES`].
pub const ALLOW_PRIVATE: &str = "private";

/// The addresses `private` stands for in an allow list, none of them routed
/// on the internet: loopback, the private and shared (100.64/10) IPv4 ranges,
/// which every cluster network is inside of, and IPv6 unique local addresses.
pub const PRIVATE_RANGES: [&str; 7] =
    ["127.0.0.0/8", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10", "::1", "fc00::/7"];

/// Replaces the word `private` in `allow` with [`PRIVATE_RANGES`].
pub(crate) fn expand_private(allow: &mut Vec<String>) {
    if !allow.iter().any(|a| a == ALLOW_PRIVATE) {
        return;
    }

    allow.retain(|a| a != ALLOW_PRIVATE && !PRIVATE_RANGES.contains(&a.as_str()));
    allow.extend(PRIVATE_RANGES.map(str::to_owned));
}

impl AccessSpec {
    /// Replaces the word `private` in the allow list with
    /// [`PRIVATE_RANGES`]. The control plane does this when an endpoint is
    /// saved, so what is stored, shown and sent to the edges is addresses
    /// only and agents of any version enforce it.
    pub fn expand_private(&mut self) {
        expand_private(&mut self.allow);
    }

    /// Whether every option has its default value.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether requests can be refused before routing (the ACME challenge
    /// location must then opt out).
    #[must_use]
    pub fn restricts(&self) -> bool {
        !self.deny.is_empty() || !self.allow.is_empty() || self.basic_auth.is_some()
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.deny.len() + self.allow.len() > 500 {
            return Err("at most 500 allow and deny entries".into());
        }

        if let Some(a) = self.deny.iter().chain(&self.allow).find(|a| !valid_ip_or_cidr(a)) {
            return Err(format!("`{a}` is not an IP address or CIDR"));
        }

        if let Some(b) = &self.basic_auth {
            if b.realm.is_empty()
                || b.realm.len() > 64
                || !b.realm.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'.' | b'-' | b'_'))
            {
                return Err("basic auth realm: letters, digits, spaces, `.`, `-` and `_`".into());
            }

            if b.users.is_empty() || b.users.len() > 100 {
                return Err("basic auth needs 1–100 users".into());
            }

            let mut seen = std::collections::BTreeSet::new();

            for u in &b.users {
                if u.user.is_empty()
                    || u.user.len() > 64
                    || !u.user.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_' | b'@'))
                {
                    return Err(format!("basic auth user `{}`: letters, digits, `.`, `-`, `_` and `@`", u.user));
                }

                if !seen.insert(u.user.as_str()) {
                    return Err(format!("basic auth user `{}` is listed twice", u.user));
                }

                if !valid_crypt_hash(&u.hash) {
                    return Err(format!("basic auth user `{}` has no password", u.user));
                }
            }
        }

        if let Some(h) = &self.hotlink {
            if h.extensions.is_empty() {
                return Err("hotlink protection needs at least one file type".into());
            }

            valid_extensions(&h.extensions)?;

            if h.referers.len() > 50 {
                return Err("at most 50 allowed referers".into());
            }

            if let Some(r) = h.referers.iter().find(|r| !super::valid_domain(r)) {
                return Err(format!("referer `{r}`: a domain or *.domain"));
            }
        }

        Ok(())
    }

    /// The managed `htpasswd` file content.
    #[must_use]
    pub fn htpasswd(&self) -> Option<String> {
        self.basic_auth.as_ref().map(|b| b.users.iter().map(|u| format!("{}:{}\n", u.user, u.hash)).collect())
    }
}
