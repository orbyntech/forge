//! `forge registries`: container registry credentials.

use clap::{Args, Subcommand, ValueEnum};
use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Global;
use crate::admincmd::enc;
use crate::cmds::confirm;
use crate::error::Result;
use crate::out::Col;
use crate::{connect, target};

use super::common::{by_name, read_secret, show};

#[derive(ValueEnum, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum RegistryKind {
    DockerHub,
    Ghcr,
    Gitlab,
    Ecr,
    Custom,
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
];

/// The body of `POST /api/v1/registries` and `PUT /api/v1/registries/{id}`;
/// `secret` is what `--secret-stdin` read.
pub(super) fn registry_body(name: String, f: RegistryFlags, secret: Option<String>) -> Result<Value> {
    Ok(json!({
        "name": name, "kind": f.kind, "host": f.host, "username": f.username,
        "secret": secret, "allow_push": f.allow_push,
    }))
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
        RegistriesCmd::Remove { registry, yes } => {
            let id = by_name(&mut api, PATH, "registry", &registry).await?;
            confirm(g, yes, &format!("Remove registry {registry} and its stored credentials?"))?;
            api.call(Method::DELETE, &format!("{PATH}/{}", enc(&id)), None).await?;
            Ok(())
        }
    }
}
