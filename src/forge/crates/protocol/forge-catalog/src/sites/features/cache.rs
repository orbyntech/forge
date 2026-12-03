//! Proxy cache and compression.

use serde::{Deserialize, Serialize};

use super::*;

/// Proxy cache (`proxy_cache`) for the endpoint's proxied routes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CacheSpec {
    /// Variables only, such as `$scheme$request_method$host$request_uri`.
    #[serde(default = "cache_key")]
    pub key: String,
    /// File extensions to cache (`css`, `js`); empty caches every response
    /// the upstream allows.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// How long `200`/`301`/`302` responses stay fresh.
    #[serde(default = "cache_ttl")]
    pub ttl_minutes: u32,
    /// Ignore the upstream's `Cache-Control`, `Expires` and `Set-Cookie`.
    #[serde(default)]
    pub ignore_headers: bool,
    #[serde(default = "cache_size")]
    pub max_size_mb: u32,
}

pub(crate) fn cache_key() -> String {
    "$scheme$request_method$host$request_uri".into()
}
pub(crate) const fn cache_ttl() -> u32 {
    60
}
pub(crate) const fn cache_size() -> u32 {
    1024
}

impl CacheSpec {
    pub(crate) fn validate(&self) -> Result<(), String> {
        let k = &self.key;
        if k.is_empty()
            || k.len() > 200
            || !k.starts_with('$')
            || !k.bytes().all(|b| b == b'$' || b == b'_' || b.is_ascii_alphanumeric())
            || k.contains("$$")
        {
            return Err("cache key: nginx variables only, such as $scheme$host$request_uri".into());
        }

        valid_extensions(&self.extensions)?;

        if !(1..=525_600).contains(&self.ttl_minutes) || !(1..=1_048_576).contains(&self.max_size_mb) {
            return Err("cache: TTL 1–525600 minutes, size 1–1048576 MB".into());
        }

        Ok(())
    }
}

/// Gzip compression for this endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GzipSpec {
    #[serde(default = "gzip_level")]
    pub level: u8,
    /// MIME types besides `text/html` (always compressed).
    #[serde(default = "gzip_types")]
    pub types: Vec<String>,
}

pub(crate) const fn gzip_level() -> u8 {
    5
}
pub(crate) fn gzip_types() -> Vec<String> {
    ["text/css", "text/plain", "application/javascript", "application/json", "image/svg+xml"].map(String::from).to_vec()
}

impl GzipSpec {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !(1..=9).contains(&self.level) {
            return Err("gzip level: 1–9".into());
        }

        let mime = |t: &str| {
            let ok = |s: &str| {
                !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
            };
            t.len() <= 100 && t.split_once('/').is_some_and(|(a, b)| ok(a) && (b == "*" || ok(b)))
        };

        if self.types.len() > 50 {
            return Err("at most 50 gzip types".into());
        }

        match self.types.iter().find(|t| !mime(t)) {
            Some(t) => Err(format!("`{t}` is not a MIME type")),
            None => Ok(()),
        }
    }
}
