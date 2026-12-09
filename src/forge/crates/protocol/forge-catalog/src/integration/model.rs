//! The integration notes model, shared usage steps and the lookup by package id.

use serde::Serialize;

use super::{databases, infra, ops, runtimes, web};

/// A variable written to `/etc/forge/pkgs/<id>.env`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Export {
    pub name: &'static str,
    pub meaning: &'static str,
    /// Generated on the node and kept there (never sent to Forge).
    pub secret: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Integration {
    /// One paragraph: why you install it and what Forge does with it.
    pub role: &'static str,
    pub exports: &'static [Export],
    /// systemd units or containers it runs.
    pub services: &'static [&'static str],
    /// `(path, what lives there)`.
    pub paths: &'static [(&'static str, &'static str)],
    /// Forge features that use it.
    pub used_by: &'static [&'static str],
    /// How a service uses it, step by step.
    pub usage: &'static [&'static str],
}

pub(super) const RUNTIME_USAGE: &[&str] = &[
    "Add it under Runtime dependencies in a service's Configuration tab, with the version you need.",
    "On Deploy, Forge installs it on every node of the app that lacks it and waits for the install.",
    "The app's launcher puts it on PATH, so the start command can call it directly.",
];
pub(super) const DB_USAGE: &[&str] = &[
    "Install it on the node that should hold the data (bind to localhost unless other nodes connect).",
    "In the service's Configuration → Package variables, select this package.",
    "Read the FORGE_PKG_* variables in the app (or map them: DATABASE_URL=${FORGE_PKG_…_URL} in your code).",
];

pub(super) const SERVICE_USAGE: &[&str] = &[
    "Install it on the node that should run it; bind to all interfaces only if other nodes or users connect.",
    "Generated credentials stay in /etc/forge/pkgs/<package>.env on the node.",
    "To publish it under a domain, add an Ingress endpoint with a node target on its port.",
];

/// Integration notes for a package id.
#[must_use]
pub fn integration(id: &str) -> Option<Integration> {
    runtimes::integration(id)
        .or_else(|| web::integration(id))
        .or_else(|| databases::integration(id))
        .or_else(|| infra::integration(id))
        .or_else(|| ops::integration(id))
}
