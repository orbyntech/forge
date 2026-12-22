//! Output, confirmation and lookup helpers shared by the command groups.

use std::io::{BufRead, IsTerminal, Write};

use serde_json::Value;

use crate::Global;
use crate::api::Api;
pub(crate) use crate::encode::enc;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};

pub(crate) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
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

/// Asks for confirmation of a mutation unless `--yes`. Deletes use
/// [`super::confirm_delete`] instead, which `--yes` cannot skip.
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

/// The rows of a list answer (an array, or nothing).
pub(crate) fn rows_of(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        _ => Vec::new(),
    }
}

/// Rows of a list endpoint that pages with a `before=<created_at ms>`
/// cursor and caps one request at `per_request` rows (`/jobs`,
/// `/deployments`): asks page after page until `want` rows (`None`: up to
/// 10,000) or the end. Returns the rows and whether more may exist.
pub(crate) async fn created_at_pages(
    api: &mut Api,
    path: &str,
    want: Option<usize>,
    per_request: usize,
    mut before: Option<i64>,
) -> Result<(Vec<Value>, bool)> {
    let want = want.unwrap_or(10_000);
    let sep = if path.contains('?') { '&' } else { '?' };
    let mut rows = Vec::new();

    loop {
        let per = want.saturating_sub(rows.len()).clamp(1, per_request);
        let mut p = format!("{path}{sep}limit={per}");

        if let Some(b) = before {
            p.push_str(&format!("&before={b}"));
        }

        let page = rows_of(api.get(&p).await?);
        let full = page.len() >= per;
        before = page.last().and_then(|r| r["created_at"].as_i64());
        rows.extend(page);

        if !full || before.is_none() {
            return Ok((rows, false));
        }

        if rows.len() >= want {
            return Ok((rows, true));
        }
    }
}
