//! Resolving the target server and building an authenticated client.

use super::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::{creds, ctx};

/// The connection a command runs against, resolved once at start.
#[derive(Debug, Clone)]
pub struct Target {
    pub context: Option<String>,
    pub server: String,
    pub ca_file: Option<String>,
    pub instance_id: Option<String>,
    pub default_cluster: Option<String>,
}

/// Resolves flags → environment → current context (snapshotted once).
pub fn target(g: &Global) -> Result<Target> {
    let cfg = ctx::Config::load()?;

    // An explicit --server / FORGE_SERVER stands on its own, unless it is the
    // current context's server: then that context still applies (its CA, its
    // remembered tunnel ports), so a shell with FORGE_SERVER set behaves like
    // one that selected the context.
    let same_as_current = || {
        let s = g.server.as_deref()?;
        let name = cfg.current.clone()?;
        let c = cfg.contexts.get(&name)?;
        (ctx::normalise_server(s).ok()? == c.server).then_some(name)
    };
    let name = g.context.clone().or_else(|| if g.server.is_some() { same_as_current() } else { cfg.current.clone() });
    if let Some(name) = name {
        let c = cfg.get(&name)?.clone();

        if let Some(s) = &g.server
            && ctx::normalise_server(s)? != c.server
        {
            return Err(CliError::usage(format!(
                "--server {s} does not match context `{name}` ({}); drop one of them",
                c.server
            )));
        }

        return Ok(Target {
            context: Some(name),
            server: c.server,
            ca_file: c.ca_file,
            instance_id: c.instance_id,
            default_cluster: c.default_cluster,
        });
    }

    let server = match (&g.server, std::env::var("FORGE_URL").ok().filter(|s| !s.is_empty())) {
        (Some(s), _) => s.clone(),
        (None, Some(legacy)) => {
            crate::errln!("forge: FORGE_URL is deprecated; use FORGE_SERVER or a context");
            legacy
        }
        (None, None) => {
            return Err(CliError::usage("no context selected: run `forge contexts add <name> --server <url>` first"));
        }
    };

    Ok(Target {
        context: None,
        server: ctx::normalise_server(&server)?,
        ca_file: None,
        instance_id: None,
        default_cluster: None,
    })
}

/// An authenticated client for `t`.
pub async fn connect(g: &Global, t: &Target) -> Result<Api> {
    let mut api = if let Some(token) = &g.token {
        Api::with_token(t.server.clone(), t.ca_file.as_deref(), token.clone())?
    } else if let Some(name) = &t.context {
        let tokens = creds::for_server(name, &t.server)?
            .ok_or_else(|| CliError::auth(format!("not signed in to `{name}`: run `forge auth login`")))?;
        Api::with_context(t.server.clone(), t.ca_file.as_deref(), name.clone(), tokens)?
    } else {
        return Err(CliError::auth(
            "no credentials: sign in with a context, or set FORGE_TOKEN together with FORGE_SERVER",
        ));
    };

    api.set_interactive(!g.non_interactive && std::io::IsTerminal::is_terminal(&std::io::stdin()));

    if let Some(expected) = &g.expected_instance_id {
        let ws = api.get("/api/v1/workspace").await?;
        let actual = ws.get("id").and_then(serde_json::Value::as_str).unwrap_or_default();
        if actual != expected {
            return Err(CliError::new(
                Exit::Conflict,
                format!("server {} is workspace {actual}, not the expected {expected}; nothing was done", t.server),
            )
            .with_code("instance_mismatch"));
        }
    } else if let (Some(recorded), Some(_)) = (&t.instance_id, &g.token) {
        // A one-shot token must reach the same deployment the context recorded.
        let ws = api.get("/api/v1/workspace").await?;
        if ws.get("id").and_then(serde_json::Value::as_str) != Some(recorded.as_str()) {
            return Err(CliError::new(
                Exit::Conflict,
                "FORGE_TOKEN belongs to a different deployment than this context",
            )
            .with_code("instance_mismatch"));
        }
    }

    Ok(api)
}
