//! `forge sites` and `forge certificates`.

use clap::Subcommand;
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self};
use crate::support::confirm;
use crate::{Global, connect, target};

use super::*;

#[derive(Subcommand, Debug)]
pub enum SitesCmd {
    /// Sites (domains routed through the cluster ingress).
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One site. `--spec` prints only what `sites update --file` and
    /// `sites create --file` take, so it can be edited and sent back.
    Get {
        site: String,
        #[arg(long)]
        spec: bool,
    },
    /// Create a site from a JSON spec (`--file site.json`, `@-` for stdin):
    /// the spec fields (`name`, `domains`, `kind`, `rules`, …) at the top
    /// level with `placement`, `targets`, `standby_targets` and `dns`, as
    /// `sites get --spec` prints them. The output of `sites get` is accepted too.
    Create {
        #[arg(long)]
        file: String,
    },
    /// Replace a site's spec (the shape of `sites get --spec`; the output of
    /// `sites get` is accepted too).
    Update {
        site: String,
        #[arg(long)]
        file: String,
        #[arg(long)]
        yes: bool,
    },
    /// Render a spec without saving it: the Nginx config the edges would
    /// run (only the variant in use: `http` when `tls` is off) and the
    /// resolved upstreams. `-o json` gives the full answer.
    Preview {
        #[arg(long)]
        file: String,
    },
    /// Push the site to the ingress nodes (reloads Nginx on each edge).
    Apply {
        site: String,
        #[arg(long)]
        yes: bool,
    },
    /// Remove the site from the ingress nodes (keeps the definition).
    Remove {
        site: String,
        #[arg(long)]
        yes: bool,
    },
    /// The last lines of a site's own access or error log on one edge.
    Logs {
        site: String,
        /// The edge node to read from (id, hostname or display name).
        #[arg(long)]
        node: String,
        /// Read the error log instead of the access log.
        #[arg(long)]
        error: bool,
    },
    /// Renew the site's certificate now.
    Renew {
        site: String,
        #[arg(long)]
        yes: bool,
    },
    /// Delete a site.
    Delete {
        site: String,
        #[arg(long)]
        yes: bool,
    },
}

/// Shows a site operation's per-edge result; exit 10 when an edge failed.
pub(crate) fn site_result(g: &Global, what: &str, site: &str, v: &Value) -> Result<()> {
    let failed: Vec<String> = v["edges"]
        .as_array()
        .into_iter()
        .flatten()
        // Each edge is `{server_id, result: {job_id, status, error}}`.
        .filter(|e| e["result"]["status"] == "failed" || e["status"] == "failed")
        .map(|e| {
            format!(
                "{}: {}",
                e["server_id"].as_str().unwrap_or("?"),
                e["result"]["error"].as_str().or_else(|| e["error"].as_str()).unwrap_or("failed")
            )
        })
        .collect();
    let not_ok = v["ok"] == false;
    if failed.is_empty() && !not_ok {
        return show(g, v, None);
    }

    if g.output == out::Format::Table {
        show(g, v, None)?;
    }

    let why = if failed.is_empty() { v["error"].as_str().unwrap_or("failed").to_owned() } else { failed.join("; ") };

    Err(CliError::new(Exit::JobFailed, format!("{what} of site {site} failed: {why}")).with_code("site_failed"))
}

/// `forge sites preview` for people: the config variant the edges will run,
/// as plain text, then the resolved upstreams.
pub(crate) fn preview_text(input: &Value, v: &Value) -> String {
    let tls_off =
        input.pointer("/spec/tls").or_else(|| input.get("tls")).and_then(Value::as_str).is_none_or(|t| t == "off");
    let variant =
        v["variant"].as_str().map_or_else(|| if tls_off { "http" } else { "https" }.to_owned(), str::to_owned);
    let config = v["config"].as_str().or_else(|| v[variant.as_str()].as_str()).unwrap_or_default();
    let mut out = format!("# Nginx config ({variant}{})\n", if variant == "http" { ", tls off" } else { "" });
    out.push_str(config.trim_end());
    out.push('\n');

    if let Some(custom) = v["custom"].as_str().filter(|c| !c.trim().is_empty()) {
        out.push_str("\n# Custom config\n");
        out.push_str(custom.trim_end());
        out.push('\n');
    }

    let mut lines = Vec::new();

    for t in v["targets"].as_array().into_iter().flatten() {
        let target = match &t["target"] {
            Value::Object(m) => m
                .iter()
                .map(|(k, x)| format!("{k}={}", x.as_str().map_or_else(|| x.to_string(), str::to_owned)))
                .collect::<Vec<_>>()
                .join(" "),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };

        let ups: Vec<String> = t["upstreams"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|u| {
                let mut s = u["address"].as_str().unwrap_or("?").to_owned();
                if let Some(st) = u["state"].as_str().filter(|s| !s.is_empty()) {
                    s.push_str(&format!(" ({st})"));
                }

                s
            })
            .collect();
        let standby = if t["standby"] == true { " [standby]" } else { "" };
        lines.push(format!(
            "  {target}{standby} -> {}",
            if ups.is_empty() { "(none)".to_owned() } else { ups.join(", ") }
        ));
    }

    if lines.is_empty() {
        for (list, standby) in [(&v["upstreams"], ""), (&v["standby"], " [standby]")] {
            for u in list.as_array().into_iter().flatten() {
                let a = u
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| u["address"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| u.to_string());
                lines.push(format!("  {a}{standby}"));
            }
        }
    }

    out.push_str("\n# Upstreams\n");

    if lines.is_empty() {
        out.push_str("  (none)\n");
    }

    for l in lines {
        out.push_str(&l);
        out.push('\n');
    }

    out
}

/// The body `POST /sites` and `PUT /sites/{id}` take, from a site as
/// `GET /sites/{id}` returns it (`{name, config: {spec, placement, …}}`,
/// possibly under `result`). A body already in that shape is returned as is.
pub(crate) fn site_spec(v: Value) -> Value {
    let site = if v.get("result").is_some_and(|r| r.get("config").is_some()) { v["result"].clone() } else { v };
    let Some(config) = site.get("config").and_then(Value::as_object) else { return site };

    let mut out = config.get("spec").and_then(Value::as_object).cloned().unwrap_or_default();

    if let Some(name) = site.get("name") {
        out.insert("name".into(), name.clone());
    }

    // `placement` replaces the older `edges` / `cluster_id` fields.
    for key in ["placement", "targets", "standby_targets", "dns"] {
        if let Some(x) = config.get(key).filter(|x| !x.is_null()) {
            out.insert(key.into(), x.clone());
        }
    }

    Value::Object(out)
}

/// A site body from `--file`, in either shape (see [`site_spec`]).
pub(crate) async fn site_file(api: &mut Api, method: &str, path: &str, file: &str) -> Result<Value> {
    let body = site_spec(read_json(file)?);
    check_body(api, method, path, &body).await?;

    Ok(body)
}

pub(crate) async fn site_id(api: &mut Api, s: &str) -> Result<String> {
    Ok(id_of(&resolve(api, "/api/v1/sites", "", &["name"], "site", s).await?))
}

pub async fn sites(g: &Global, cmd: SitesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        SitesCmd::List { paging } => {
            let v = api.get("/api/v1/sites").await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[("ID", "/id"), ("NAME", "/name"), ("UPDATED", "/updated_at")]),
                paging,
            );
            Ok(())
        }
        SitesCmd::Get { site, spec } => {
            let id = site_id(&mut api, &site).await?;
            let v = api.get(&format!("/api/v1/sites/{id}")).await?;

            if spec {
                out::emit(&serde_json::to_string_pretty(&site_spec(v)).unwrap_or_default());
                return Ok(());
            }

            show(g, &v, None)
        }
        SitesCmd::Logs { site, node, error } => {
            let id = site_id(&mut api, &site).await?;
            let server = node_id(&mut api, &node).await?;
            let log = if error { "error" } else { "access" };
            let v = api.get(&format!("/api/v1/sites/{id}/logs?server_id={}&log={log}", enc(&server))).await?;

            // People get the log text; machine formats the whole answer.
            match v.pointer("/result/log").and_then(Value::as_str) {
                Some(text) if !g.output.is_machine() => out::emit(text),
                _ => out::result(g.output, &v, None),
            }

            Ok(())
        }
        SitesCmd::Create { file } => {
            let body = site_file(&mut api, "POST", "/api/v1/sites", &file).await?;
            show(g, &api.post("/api/v1/sites", &body).await?, None)
        }
        SitesCmd::Update { site, file, yes } => {
            let id = site_id(&mut api, &site).await?;
            let body = site_file(&mut api, "PUT", &format!("/api/v1/sites/{id}"), &file).await?;
            confirm(g, yes, &format!("Replace the spec of site {site}?"))?;
            show(g, &api.call(Method::PUT, &format!("/api/v1/sites/{id}"), Some(&body)).await?, None)
        }
        SitesCmd::Preview { file } => {
            let body = site_file(&mut api, "POST", "/api/v1/sites/preview", &file).await?;
            let v = api.post("/api/v1/sites/preview", &body).await?;

            if g.output.is_machine() {
                return show(g, &v, None);
            }

            out::emit(&preview_text(&body, &v));
            Ok(())
        }
        SitesCmd::Apply { site, yes } => {
            let id = site_id(&mut api, &site).await?;
            confirm(
                g,
                yes,
                &format!("Push site {site} to its ingress nodes ({})? Nginx reloads on each edge.", t.server),
            )?;
            let v = api.post(&format!("/api/v1/sites/{id}/apply"), &json!({})).await?;
            site_result(g, "apply", &site, &v)
        }
        SitesCmd::Remove { site, yes } => {
            let id = site_id(&mut api, &site).await?;
            confirm(g, yes, &format!("Take site {site} off the ingress nodes?"))?;
            let v = api.post(&format!("/api/v1/sites/{id}/remove"), &json!({})).await?;
            site_result(g, "remove", &site, &v)
        }
        SitesCmd::Renew { site, yes } => {
            let id = site_id(&mut api, &site).await?;
            confirm(g, yes, &format!("Renew the certificate of site {site} now ({})?", t.server))?;
            let v = api.post(&format!("/api/v1/sites/{id}/renew"), &json!({})).await?;
            site_result(g, "renew", &site, &v)
        }
        SitesCmd::Delete { site, yes } => {
            let id = site_id(&mut api, &site).await?;
            confirm(g, yes, &format!("Delete site {site}?"))?;
            show(g, &api.call(Method::DELETE, &format!("/api/v1/sites/{id}"), None).await?, None)
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum CertificatesCmd {
    /// Uploaded and issued certificates.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Upload a certificate from a JSON spec (`--file cert.json`; holds the PEMs).
    Create {
        #[arg(long)]
        file: String,
    },
    /// Delete a certificate.
    Delete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn certificates(g: &Global, cmd: CertificatesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        CertificatesCmd::List { paging } => {
            let v = api.get("/api/v1/certificates").await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("DOMAINS", "/domains"),
                    ("EXPIRES", "/not_after"),
                    ("ISSUER", "/issuer"),
                ]),
                paging,
            );
            Ok(())
        }
        CertificatesCmd::Create { file } => {
            let body = file_body(&mut api, "POST", "/api/v1/certificates", &file).await?;
            show(g, &api.post("/api/v1/certificates", &body).await?, None)
        }
        CertificatesCmd::Delete { id, yes } => {
            confirm(g, yes, &format!("Delete certificate {id}?"))?;
            show(g, &api.call(Method::DELETE, &format!("/api/v1/certificates/{}", enc(&id)), None).await?, None)
        }
    }
}
