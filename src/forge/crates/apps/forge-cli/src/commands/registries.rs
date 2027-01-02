//! `forge registries`: container registry credentials.

use clap::{Args, Subcommand, ValueEnum};
use forge_api_types::registry::RegistryBody;
use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;

use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::out::Col;
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm_delete};
use crate::{connect, target};

use crate::support::container::{by_name, name_of, read_secret, show};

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
    /// Images may be pushed to it; `--allow-push` alone means true, left out means false.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, default_missing_value = "true")]
    pub allow_push: Option<bool>,
}

/// What `forge registries update` changes. A flag left out keeps the
/// registry's current value (the API replaces every field, so the CLI fills
/// them in from the registry first).
#[derive(Args, Debug)]
pub struct RegistryChanges {
    #[arg(long, value_enum)]
    pub kind: Option<RegistryKind>,
    /// `host[:port]`, e.g. `ghcr.io`.
    #[arg(long)]
    pub host: Option<String>,
    #[arg(long)]
    pub username: Option<String>,
    /// Read a new password or token from stdin (never from a flag).
    #[arg(long)]
    pub secret_stdin: bool,
    /// Images may be pushed to it; `--allow-push` alone means true,
    /// `--allow-push false` turns pushing off.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, default_missing_value = "true")]
    pub allow_push: Option<bool>,
}

/// The fields of a registry `forge registries update` keeps when their flag
/// is left out (from `GET /api/v1/registries`).
#[derive(Debug, Deserialize)]
pub(super) struct CurrentRegistry {
    pub name: String,
    pub kind: forge_core::registries::RegistryKind,
    pub host: String,
    pub username: String,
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
    /// Change a registry's settings; a flag left out keeps its current value,
    /// and without `--secret-stdin` the stored secret stays (only while host,
    /// kind and user name stay the same).
    Update {
        registry: String,
        /// A new name; left out keeps the current one.
        name: Option<String>,
        #[command(flatten)]
        changes: RegistryChanges,
    },
    /// Check from the server that the stored credentials sign in and may pull images in use (the secret never leaves the server).
    Test {
        /// The registry (id or name).
        registry: String,
    },
    /// Remove a registry and its stored credentials.
    Remove {
        registry: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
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
    let allow_push = allow_push.unwrap_or(false);

    Ok(serde_json::to_value(RegistryBody { name, kind: kind.into(), host, username, secret, allow_push })?)
}

/// The body of `PUT /api/v1/registries/{id}`: `current` with the changes
/// the caller asked for; `secret` is what `--secret-stdin` read.
pub(super) fn update_body(
    current: CurrentRegistry,
    name: Option<String>,
    c: RegistryChanges,
    secret: Option<String>,
) -> Result<Value> {
    let RegistryChanges { kind, host, username, secret_stdin: _, allow_push } = c;
    let body = RegistryBody {
        name: name.unwrap_or(current.name),
        kind: kind.map_or(current.kind, Into::into),
        host: host.unwrap_or(current.host),
        username: username.unwrap_or(current.username),
        secret,
        allow_push: allow_push.unwrap_or(current.allow_push),
    };

    Ok(serde_json::to_value(body)?)
}

/// The registry `id` as `GET /api/v1/registries` lists it.
pub(super) fn find_current(all: &Value, id: &str) -> Result<CurrentRegistry> {
    let Some(found) = all.as_array().into_iter().flatten().find(|r| r["id"] == id) else {
        return Err(CliError::usage(format!("no registry with id `{id}`")).with_code("not_found"));
    };

    Ok(CurrentRegistry::deserialize(found)?)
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
        RegistriesCmd::Update { registry, name, changes } => {
            let id = by_name(&mut api, PATH, "registry", &registry).await?;
            let current = find_current(&api.get(PATH).await?, &id)?;
            let secret = read_secret(changes.secret_stdin)?;
            let b = update_body(current, name, changes, secret)?;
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
            let registry = name_of(&mut api, PATH, &id, &registry).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove registry {registry} and its stored credentials?"),
                    expected: &registry,
                    yes,
                },
            )?;
            api.call(Method::DELETE, &format!("{PATH}/{}", enc(&id)), None).await?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
