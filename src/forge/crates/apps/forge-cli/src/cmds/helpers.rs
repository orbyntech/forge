//! Output, confirmation and lookup helpers shared by the command groups.

use std::io::{BufRead, IsTerminal, Write};

use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col, Format};
use crate::{Global, connect, target};

pub(crate) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
}

pub(crate) fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub(crate) fn looks_like_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().filter(|&b| b == b'-').count() == 4
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Resolves a node by id, hostname or display name: exactly one match, never the first.
pub(crate) async fn resolve_node(api: &mut Api, node: &str) -> Result<Value> {
    if looks_like_id(node) {
        return api.get(&format!("/api/v1/servers/{node}")).await;
    }

    let all = api.get("/api/v1/servers").await?;
    let matches: Vec<&Value> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| {
            s["hostname"].as_str().is_some_and(|h| h.eq_ignore_ascii_case(node))
                || s["display_name"].as_str().is_some_and(|d| d.eq_ignore_ascii_case(node))
        })
        .collect();

    match matches.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(CliError::new(Exit::NotFound, format!("no node named `{node}` that you can see"))),
        many => {
            let ids: Vec<String> = many
                .iter()
                .map(|s| format!("{} ({})", s["id"].as_str().unwrap_or("?"), s["hostname"].as_str().unwrap_or("?")))
                .collect();
            Err(CliError::usage(format!("`{node}` matches {} nodes; use an id: {}", many.len(), ids.join(", ")))
                .with_code("ambiguous"))
        }
    }
}

/// Asks for confirmation of a mutation unless `--yes`.
pub(crate) fn confirm(g: &Global, yes: bool, what: &str) -> Result<()> {
    if yes {
        return Ok(());
    }

    if g.non_interactive || !std::io::stdin().is_terminal() {
        return Err(CliError::usage(format!("{what}: confirmation needed; pass --yes in non-interactive use")));
    }

    crate::errp!("{what}\nType `yes` to continue: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;

    if line.trim() == "yes" { Ok(()) } else { Err(CliError::new(Exit::General, "cancelled").with_code("cancelled")) }
}

pub async fn simple_get(g: &Global, path: &str) -> Result<()> {
    let t = target(g)?;
    let mut api = match connect(g, &t).await {
        Ok(a) => a,
        // Public endpoints work without signing in.
        Err(e) if e.exit == Exit::Auth => Api::anonymous(t.server.clone(), t.ca_file.as_deref())?,
        Err(e) => return Err(e),
    };

    let v = api.get(path).await?;

    show(g, &v, None)
}

pub async fn version(g: &Global) -> Result<()> {
    let client = json!({ "version": crate::VERSION });

    let server = match target(g) {
        Ok(t) => Api::anonymous(t.server.clone(), t.ca_file.as_deref())?.get("/api/version").await.ok(),
        Err(_) => None,
    };

    let v = json!({ "client": client, "server": server });

    if g.output == Format::Table {
        crate::outln!("client  {}", crate::VERSION);

        match &server {
            Some(s) => crate::outln!(
                "server  {} (build {})",
                s["version"].as_str().unwrap_or("?"),
                s["build"].as_str().unwrap_or("?")
            ),
            None => crate::outln!("server  (not connected)"),
        }

        return Ok(());
    }

    show(g, &v, None)
}
