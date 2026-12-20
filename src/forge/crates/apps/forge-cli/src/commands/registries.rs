//! `forge registries`: container registry credentials.

use clap::{Args, Subcommand, ValueEnum};
use forge_api_types::registry::RegistryBody;
use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;

use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::out::Col;
use crate::support::confirm;
use crate::support::lookup::enc;
use crate::{connect, target};

use crate::support::container::{by_name, read_secret, show};

#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum RegistryKind {
    DockerHub,
    Ghcr,
    Gitlab,
    Ecr,
    Custom,
}

impl From<RegistryKind> for forge_core::registries::RegistryKind {
    fn from(k: RegistryKind) -> Self {
        match k {
            RegistryKind::DockerHub => Self::DockerHub,
            RegistryKind::Ghcr => Self::Ghcr,
            RegistryKind::Gitlab => Self::Gitlab,
            RegistryKind::Ecr => Self::Ecr,
            RegistryKind::Custom => Self::Custom,
        }
    }
}

#[derive(Args, Debug)]
pub struct RegistryFlags {
    #[arg(long, value_enum)]
    pub kind: RegistryKind,
    /// `host[:port]`, e.g. `ghcr.io`.
    #[arg(long)]
    pub host: String,
    #[arg(long)]
    pub username: String,
    /// Read the password or token from stdin (never from a flag).
    #[arg(long)]
    pub secret_stdin: bool,
    /// Images may be pushed to it.
    #[arg(long)]
    pub allow_push: bool,
}

#[derive(Subcommand, Debug)]
pub enum RegistriesCmd {
    /// Registries of the workspace (credentials are never shown).
    List,
    /// Add a registry: `printf %s "$TOKEN" | forge registries add ghcr --kind ghcr --host ghcr.io --username me --secret-stdin`.
    Add {
        name: String,
        #[command(flatten)]
        flags: RegistryFlags,
    },
    /// Replace a registry's settings; without `--secret-stdin` the stored
    /// secret stays (only while host, kind and user name stay the same).
    Update {
        registry: String,
        name: String,
        #[command(flatten)]
        flags: RegistryFlags,
    },
    /// Sign in to a registry from the server with its stored credentials (the secret never leaves the server).
    Test {
        /// The registry (id or name).
        registry: String,
    },
    /// Remove a registry and its stored credentials.
    Remove {
        registry: String,
        #[arg(long)]
        yes: bool,
    },
}

const REGISTRY_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("KIND", "/kind"),
    ("HOST", "/host"),
    ("USER", "/username"),
    ("PUSH", "/allow_push"),
    ("LAST CHECK", "/last_status"),
    ("CHECKED", "/last_checked"),
];

/// The body of `POST /api/v1/registries` and `PUT /api/v1/registries/{id}`;
/// `secret` is what `--secret-stdin` read.
pub(super) fn registry_body(name: String, f: RegistryFlags, secret: Option<String>) -> Result<Value> {
    let RegistryFlags { kind, host, username, secret_stdin: _, allow_push } = f;

    Ok(serde_json::to_value(RegistryBody { name, kind: kind.into(), host, username, secret, allow_push })?)
}

/// What [`check_outcome`] reads of `POST /api/v1/registries/{id}/test`.
#[derive(Deserialize)]
struct CheckAnswer {
    #[serde(default)]
    ok: bool,
    status: Option<String>,
    /// Absent reads as no message.
    #[serde(default)]
    message: String,
}

/// A failed sign-in check is an error (exit 1, code `registry_check_failed`).
pub(super) fn check_outcome(v: &Value) -> Result<()> {
    let answer = CheckAnswer::deserialize(v)?;

    if answer.ok {
        return Ok(());
    }

    let status = answer.status.as_deref().unwrap_or("error");
    let message = answer.message;

    Err(CliError::new(Exit::General, format!("registry check: {status}: {message}")).with_code("registry_check_failed"))
}

pub async fn registries(g: &Global, cmd: RegistriesCmd) -> Result<()> {
    const PATH: &str = "/api/v1/registries";
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let body = |name: String, f: RegistryFlags| -> Result<Value> {
        let secret = read_secret(f.secret_stdin)?;

        registry_body(name, f, secret)
    };

    match cmd {
        RegistriesCmd::List => show(g, &api.get(PATH).await?, Some(REGISTRY_COLS)),
        RegistriesCmd::Add { name, flags } => {
            let b = body(name, flags)?;
            show(g, &api.post(PATH, &b).await?, None)
        }
        RegistriesCmd::Update { registry, name, flags } => {
            let id = by_name(&mut api, PATH, "registry", &registry).await?;
            let b = body(name, flags)?;
            show(g, &api.call(Method::PUT, &format!("{PATH}/{}", enc(&id)), Some(&b)).await?, None)
        }
        RegistriesCmd::Test { registry } => {
            let id = by_name(&mut api, PATH, "registry", &registry).await?;
            let v = api.call(Method::POST, &format!("{PATH}/{}/test", enc(&id)), None).await?;

            show(g, &v, None)?;

            check_outcome(&v)
        }
        RegistriesCmd::Remove { registry, yes } => {
            let id = by_name(&mut api, PATH, "registry", &registry).await?;
            confirm(g, yes, &format!("Remove registry {registry} and its stored credentials?"))?;
            api.call(Method::DELETE, &format!("{PATH}/{}", enc(&id)), None).await?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
