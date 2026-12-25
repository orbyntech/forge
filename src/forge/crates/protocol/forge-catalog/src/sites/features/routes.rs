//! Paths and the managed folders, and path rules: proxy, redirect and static.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Balance, check_standby, check_weights};
use crate::ingress::Target;

use super::*;

/// Directory of the managed `htpasswd` files (one per endpoint).
pub const HTPASSWD_DIR: &str = "/etc/nginx/forge/htpasswd";
/// Directory of the per-endpoint proxy caches.
pub const CACHE_DIR: &str = "/var/cache/nginx/forge";
/// Directory of the per-endpoint access and error logs.
pub const LOG_DIR: &str = "/var/log/nginx/forge";

pub(crate) const fn yes() -> bool {
    true
}

/// What a path rule (or the endpoint's default `/` rule) does with a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    /// Reverse proxy to one target (a service may still have several replicas).
    #[default]
    Proxy,
    /// Several targets with weights, standbys and a balancing method.
    Balancer,
    /// An HTTP redirect to another URL.
    Redirect,
    /// Files from a directory on the edge (inside an approved file root).
    Static,
}

impl RuleKind {
    /// Whether this rule proxies to upstreams.
    #[must_use]
    pub fn is_proxy(&self) -> bool {
        *self == Self::Proxy
    }
    /// Whether requests go to upstreams.
    #[must_use]
    pub fn proxies(self) -> bool {
        matches!(self, Self::Proxy | Self::Balancer)
    }
}

/// How a rule's path matches the request URI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    #[default]
    Prefix,
    Exact,
    /// A case-sensitive PCRE regex (`location ~`).
    Regex,
}

/// Per-rule proxy options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyOptions {
    /// Send the client's `Host` (else the upstream's address).
    #[serde(default = "yes")]
    pub preserve_host: bool,
    /// Remove the matched prefix before proxying (prefix rules ending in `/`).
    #[serde(default)]
    pub strip_prefix: bool,
    #[serde(default = "read_timeout")]
    pub read_timeout_s: u32,
    #[serde(default = "connect_timeout")]
    pub connect_timeout_s: u32,
    /// Response buffering; turn off for streaming responses (SSE).
    #[serde(default = "yes")]
    pub buffering: bool,
}

pub(crate) const fn read_timeout() -> u32 {
    300
}
pub(crate) const fn connect_timeout() -> u32 {
    5
}

impl Default for ProxyOptions {
    fn default() -> Self {
        Self {
            preserve_host: true,
            strip_prefix: false,
            read_timeout_s: read_timeout(),
            connect_timeout_s: connect_timeout(),
            buffering: true,
        }
    }
}

impl ProxyOptions {
    /// Whether every option has its default value.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if !(1..=3600).contains(&self.read_timeout_s) || !(1..=300).contains(&self.connect_timeout_s) {
            return Err("timeouts: read 1–3600 s, connect 1–300 s".into());
        }

        Ok(())
    }
}

/// Where a redirect rule sends the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedirectTo {
    /// `https://host[:port][/path]`.
    pub to: String,
    #[serde(default = "moved")]
    pub code: u16,
    /// Append the request's path and query to `to`.
    #[serde(default = "yes")]
    pub keep_path: bool,
}

pub(crate) const fn moved() -> u16 {
    301
}

impl RedirectTo {
    pub(crate) fn validate(&self) -> Result<(), String> {
        valid_code(self.code)?;
        valid_url(&self.to)
    }

    /// The `return` target: with `keep_path`, the request URI (which starts
    /// with `/`) follows the URL without a doubled slash.
    pub(crate) fn target(&self, uri_var: &str) -> String {
        if self.keep_path { format!("{}{uri_var}", self.to.trim_end_matches('/')) } else { self.to.clone() }
    }
}

/// A static site: a directory on the edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticRoot {
    /// Absolute directory; the control plane checks it is inside an approved
    /// file root on every edge.
    pub root: String,
    #[serde(default = "index_html")]
    pub index: String,
    /// Single-page app: unknown paths serve `/index.html`.
    #[serde(default)]
    pub spa: bool,
}

pub(crate) fn index_html() -> String {
    "index.html".into()
}

impl StaticRoot {
    pub(crate) fn validate(&self) -> Result<(), String> {
        valid_dir(&self.root)?;

        if self.index.is_empty()
            || self.index.len() > 64
            || !self.index.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            || self.index.starts_with('.')
        {
            return Err("index file: a file name such as index.html".into());
        }

        Ok(())
    }
}

/// A path rule: requests whose URI matches go to its targets, a redirect or
/// a static directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteRule {
    /// `/api/` (prefix), `/health` (exact) or `\.php$` (regex).
    pub path: String,
    #[serde(default)]
    pub match_kind: MatchKind,
    #[serde(default)]
    pub kind: RuleKind,
    /// Typed targets, resolved by the control plane into `upstreams`/`standby`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Target>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standby_targets: Vec<Target>,
    #[serde(default)]
    pub upstreams: Vec<String>,
    #[serde(default)]
    pub standby: Vec<String>,
    /// Relative weights of active upstreams, as on the endpoint's default
    /// rule. Left out when there are none: only agents with the
    /// `rule_weights` fact read it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub weights: BTreeMap<String, u32>,
    #[serde(default)]
    pub balance: Balance,
    #[serde(default = "yes")]
    pub websockets: bool,
    #[serde(default, skip_serializing_if = "ProxyOptions::is_default")]
    pub proxy: ProxyOptions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<RedirectTo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_root: Option<StaticRoot>,
}

impl RouteRule {
    pub(crate) fn validate(&self) -> Result<(), String> {
        valid_path(&self.path, self.match_kind)?;

        if self.match_kind == MatchKind::Prefix && self.path == "/" {
            return Err("the `/` rule is the endpoint's default route; set its type on the Routing page".into());
        }

        if self.proxy.strip_prefix && (self.match_kind != MatchKind::Prefix || !self.path.ends_with('/')) {
            return Err(format!("strip prefix needs a prefix rule ending in `/` (`{}`)", self.path));
        }

        self.proxy.validate()?;

        let named = |e: String| format!("rule `{}`: {e}", self.path);
        check_kind(self.kind, &self.upstreams, &self.standby, self.redirect.as_ref(), self.static_root.as_ref())
            .map_err(named)?;

        if self.kind.proxies() {
            check_weights(&self.weights, &self.upstreams).map_err(|e| named(e.into()))?;
            check_standby(self.balance, &self.standby).map_err(|e| named(e.into()))?;
        }

        Ok(())
    }

    /// The `location` line opening this rule.
    pub(crate) fn location(&self) -> String {
        match self.match_kind {
            MatchKind::Prefix => format!("location {}", self.path),
            MatchKind::Exact => format!("location = {}", self.path),
            MatchKind::Regex => format!("location ~ \"{}\"", self.path),
        }
    }
}

/// Checks what a rule of `kind` needs (shared by path rules and the default rule).
pub(crate) fn check_kind(
    kind: RuleKind,
    upstreams: &[String],
    standby: &[String],
    redirect: Option<&RedirectTo>,
    static_root: Option<&StaticRoot>,
) -> Result<(), String> {
    match kind {
        RuleKind::Proxy | RuleKind::Balancer => {
            if upstreams.is_empty() {
                return Err("at least one upstream (host:port) is required".into());
            }

            if let Some(u) = upstreams.iter().chain(standby).find(|u| !super::valid_upstream(u)) {
                return Err(format!("invalid upstream `{u}` (use host:port)"));
            }
        }
        RuleKind::Redirect => redirect.ok_or("a redirect needs a target URL")?.validate()?,
        RuleKind::Static => static_root.ok_or("a static site needs a directory")?.validate()?,
    }

    Ok(())
}
