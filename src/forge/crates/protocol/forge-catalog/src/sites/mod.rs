//! Reverse-proxy endpoints (Nginx) shared by the control plane and the node helper.
//!
//! The helper renders the managed config (the read-only *main
//! configuration*) from a typed [`SiteSpec`]: domains and ports, path rules
//! (proxy, load balancer, redirect, static), cache, compression, access
//! control, redirects, TLS and logs. Only the *custom configuration* is free
//! text. It is kept in its own include file (`/etc/nginx/forge/custom/<site>.conf`),
//! checked against an allowlist, tested with `nginx -t` and rolled back
//! automatically if the test fails.

mod custom;
mod custom_allow;
mod features;
mod paths;
mod render;
mod spec;
mod upstream;
mod validate;

#[cfg(test)]
mod balance_tests;
#[cfg(test)]
mod tests;

pub use custom::*;
pub use custom_allow::*;
pub use features::{
    ALLOW_PRIVATE, AccessSpec, BasicAuth, BasicAuthUser, CACHE_DIR, CacheSpec, GzipSpec, HTPASSWD_DIR, Hotlink,
    LOG_DIR, MatchKind, PRIVATE_RANGES, ProxyOptions, RedirectRule, RedirectTo, RouteRule, RuleKind, StaticRoot,
    valid_crypt_hash, valid_dir, valid_url,
};
pub use spec::*;
pub(crate) use upstream::*;
