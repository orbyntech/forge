//! `forge contexts`: saved servers and the current one.

use std::path::PathBuf;

use clap::Subcommand;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::{Global, creds, ctx};

use crate::support::*;

#[derive(Subcommand, Debug)]
pub enum ContextsCmd {
    /// Add a context and make it current (unless --no-use).
    Add {
        name: String,
        /// Server URL (https; http only for localhost).
        #[arg(long)]
        server: String,
        /// Extra CA certificate (PEM) for an on-premises server.
        #[arg(long)]
        ca_file: Option<PathBuf>,
        #[arg(long)]
        no_use: bool,
    },
    /// List contexts.
    List,
    /// Switch the current context.
    Use { name: String },
    /// Show the current context.
    Current,
    /// Change a context's settings (changing the server clears its login).
    Update {
        name: String,
        #[arg(long)]
        server: Option<String>,
        #[arg(long)]
        ca_file: Option<PathBuf>,
        #[arg(long)]
        default_cluster: Option<String>,
    },
    /// Remove a context and its stored login (revoked on the server first).
    /// Asks you to type the context name at the terminal first.
    Remove { name: String },
}

pub async fn contexts(g: &Global, cmd: ContextsCmd) -> Result<()> {
    match cmd {
        ContextsCmd::Add { name, server, ca_file, no_use } => {
            ctx::valid_context_name(&name)?;
            let server = ctx::normalise_server(&server)?;
            let ca = ca_file.map(|p| p.to_string_lossy().into_owned());
            ctx::Config::update(|c| {
                if c.contexts.contains_key(&name) {
                    return Err(CliError::new(
                        Exit::Conflict,
                        format!("context `{name}` exists; use `forge contexts update`"),
                    ));
                }

                c.contexts
                    .insert(name.clone(), ctx::Context { server: server.clone(), ca_file: ca, ..Default::default() });

                if !no_use || c.current.is_none() {
                    c.current = Some(name.clone());
                }

                Ok(())
            })?;
            crate::errln!("Added context `{name}` → {server}. Sign in with: forge auth login");
            show(g, &json!({ "name": name, "server": server }), None)
        }
        ContextsCmd::List => {
            let cfg = ctx::Config::load()?;
            let rows: Vec<Value> = cfg
                .contexts
                .iter()
                .map(|(n, c)| {
                    let signed_in = creds::load(n).ok().flatten().is_some_and(|t| t.server == c.server);
                    json!({
                        "current": if cfg.current.as_deref() == Some(n) { "*" } else { "" },
                        "name": n, "server": c.server, "user": c.user, "instance_id": c.instance_id,
                        "signed_in": signed_in,
                    })
                })
                .collect();
            show(
                g,
                &Value::Array(rows),
                Some(&[
                    ("", "/current"),
                    ("NAME", "/name"),
                    ("SERVER", "/server"),
                    ("USER", "/user"),
                    ("SIGNED IN", "/signed_in"),
                ]),
            )
        }
        ContextsCmd::Use { name } => {
            ctx::Config::update(|c| {
                c.get(&name)?;
                c.current = Some(name.clone());
                Ok(())
            })?;
            show(g, &json!({ "current": name }), None)
        }
        ContextsCmd::Current => {
            let cfg = ctx::Config::load()?;
            let name = cfg.current.clone().ok_or_else(|| CliError::new(Exit::NotFound, "no current context"))?;
            let c = cfg.get(&name)?;
            show(g, &json!({ "name": name, "server": c.server, "user": c.user, "instance_id": c.instance_id }), None)
        }
        ContextsCmd::Update { name, server, ca_file, default_cluster } => {
            let server = server.map(|s| ctx::normalise_server(&s)).transpose()?;
            let moved = ctx::Config::update(|c| {
                let entry = c
                    .contexts
                    .get_mut(&name)
                    .ok_or_else(|| CliError::new(Exit::NotFound, format!("no context `{name}`")))?;
                let mut moved = false;

                if let Some(s) = server {
                    moved = s != entry.server;

                    if moved {
                        entry.instance_id = None;
                        entry.user = None;
                    }

                    entry.server = s;
                }

                if let Some(p) = ca_file {
                    entry.ca_file = Some(p.to_string_lossy().into_owned());
                }

                if let Some(d) = default_cluster {
                    entry.default_cluster = (!d.is_empty()).then_some(d);
                }

                Ok(moved)
            })?;

            if moved {
                creds::delete(&name)?;
                crate::errln!("The server changed: the stored login was removed. Sign in again with: forge auth login");
            }

            show(g, &json!({ "updated": name }), None)
        }
        ContextsCmd::Remove { name } => {
            let cfg = ctx::Config::load()?;
            let c = cfg.get(&name)?.clone();
            let what = format!("Remove context {name} ({}) and its stored login?", c.server);
            confirm_delete(g, &DeletePrompt { what: &what, expected: &name, yes: false })?;

            let revoked = match creds::for_server(&name, &c.server) {
                Ok(Some(tokens)) => {
                    let mut api = Api::with_context(c.server.clone(), c.ca_file.as_deref(), name.clone(), tokens)?;
                    api.logout().await.is_ok()
                }
                _ => false,
            };

            creds::delete(&name)?;
            ctx::Config::update(|cfg| {
                cfg.contexts.remove(&name);

                if cfg.current.as_deref() == Some(name.as_str()) {
                    cfg.current = None;
                }

                Ok(())
            })?;

            if !revoked {
                crate::errln!(
                    "Note: the server session was not revoked (not signed in, or the server was unreachable)."
                );
            }

            show(g, &json!({ "removed": name, "server_session_revoked": revoked }), None)
        }
    }
}
