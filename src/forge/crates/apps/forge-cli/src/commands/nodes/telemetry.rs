//! Metrics and health.

use serde_json::{Value, json};

use crate::error::{CliError, Result};
use crate::{Global, connect, target};

use crate::support::lookup::*;

use super::*;

/// Latest metrics of every node, one row each.
pub async fn metrics(g: &Global, node: Option<String>) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    if let Some(n) = node {
        let id = node_id(&mut api, &n).await?;
        return show(g, &api.get(&format!("/api/v1/servers/{id}/metrics")).await?, None);
    }

    let v = api.get("/api/v1/metrics/latest").await?;

    if g.output.is_machine() {
        return show(g, &v, None);
    }

    let names: std::collections::HashMap<String, String> = api
        .get("/api/v1/servers")
        .await?
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| (id_of(s), s["hostname"].as_str().unwrap_or("?").to_owned()))
        .collect();

    let pct = |used: &Value, total: &Value| match (used.as_f64(), total.as_f64()) {
        (Some(u), Some(t)) if t > 0.0 => json!(format!("{:.0}%", u * 100.0 / t)),
        _ => Value::Null,
    };

    let list: Vec<Value> = v
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, m)| {
            json!({
                "node": names.get(id).cloned().unwrap_or_else(|| id.clone()),
                "cpu": m["cpu"].as_f64().map(|c| format!("{c:.0}%")),
                "load1": m["load1"],
                "mem": pct(&m["mem_used"], &m["mem_total"]),
                "disk": pct(&m["disk_used"], &m["disk_total"]),
            })
        })
        .collect();

    show(
        g,
        &Value::Array(list),
        Some(&[("NODE", "/node"), ("CPU", "/cpu"), ("LOAD", "/load1"), ("MEM", "/mem"), ("DISK", "/disk")]),
    )
}

/// Subjects and prefixes are lowercase dotted names (D-085); anything else
/// can't match, so it is refused here instead of being sent.
pub(crate) fn check_subject_text(s: &str, what: &str) -> Result<()> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b)) {
        return Err(CliError::usage(format!("{what} `{s}` must use lowercase letters, digits, `.`, `-` and `_`")));
    }

    Ok(())
}

/// Health observations of a node (`GET /api/v1/observations[/history]`).
pub async fn health(
    g: &Global,
    node: String,
    prefix: Option<String>,
    history: Option<String>,
    limit: u32,
) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let id = node_id(&mut api, &node).await?;

    if let Some(subject) = history {
        check_subject_text(&subject, "subject")?;
        let v = api
            .get(&format!("/api/v1/observations/history?resource=server:{id}&subject={subject}&limit={limit}"))
            .await?;

        if g.output.is_machine() {
            return show(g, &v, None);
        }

        let rows: Vec<Value> = v["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                json!({
                    "at": e["received_at"],
                    "state": value_text(&e["value"]),
                    "reason": e["reason"],
                    "detail": e["detail"],
                })
            })
            .collect();

        return show(
            g,
            &Value::Array(rows),
            Some(&[("RECEIVED (MS)", "/at"), ("STATE", "/state"), ("REASON", "/reason"), ("DETAIL", "/detail")]),
        );
    }

    let mut path = format!("/api/v1/observations?resource=server:{id}&limit={limit}");

    if let Some(p) = prefix {
        check_subject_text(&p, "prefix")?;
        path.push_str(&format!("&subject_prefix={p}"));
    }

    let v = api.get(&path).await?;

    if g.output.is_machine() {
        return show(g, &v, None);
    }

    let rows: Vec<Value> = v["observations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| {
            json!({
                "subject": o["key"]["subject"],
                "state": value_text(&o["effective"]),
                "last": value_text(&o["value"]),
                "reason": o["reason"],
                "stale": if o["stale"] == true { "yes" } else { "no" },
            })
        })
        .collect();

    show(
        g,
        &Value::Array(rows),
        Some(&[
            ("SUBJECT", "/subject"),
            ("STATE", "/state"),
            ("LAST KNOWN", "/last"),
            ("REASON", "/reason"),
            ("STALE", "/stale"),
        ]),
    )
}
