//! Site actions: apply, remove, logs, cache, certificates.

use std::path::Path;

use forge_catalog::SiteSpec;
use forge_catalog::sites::{ACME_ROOT, Tls};
use serde_json::{Value, json};

use super::nginx::*;
use crate::error::{AgentError, AgentResult};

/// The last lines (at most 1000 and 512 KiB) of one of the endpoint's own
/// log files, and the file's size. Only the paths derived from the
/// endpoint's validated name are read.
pub(super) async fn tail(path: &str) -> AgentResult<Value> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    const MAX: u64 = 512 * 1024;

    let mut f = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(json!({ "path": path, "size": 0, "log": "", "missing": true }));
        }
        Err(e) => return Err(AgentError::io(path, e)),
    };

    let size = f.metadata().await.map_err(|e| AgentError::io(path, e))?.len();
    f.seek(std::io::SeekFrom::Start(size.saturating_sub(MAX))).await.map_err(|e| AgentError::io(path, e))?;
    let mut buf = Vec::new();
    f.take(MAX).read_to_end(&mut buf).await.map_err(|e| AgentError::io(path, e))?;
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().collect();

    // A cut-off first line is dropped when the read started mid-file.
    let skip = usize::from(size > MAX && lines.len() > 1);
    let from = lines.len().saturating_sub(1000).max(skip);

    Ok(json!({ "path": path, "size": size, "log": lines[from..].join("\n") }))
}

/// Empties the endpoint's cache directory (nginx keeps serving; entries are
/// fetched again from the upstreams).
pub(super) async fn clear_cache(dir: &str) -> AgentResult<Value> {
    let mut removed = 0u64;

    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({ "state": "cleared", "removed": 0 })),
        Err(e) => return Err(AgentError::io(dir, e)),
    };

    while let Some(e) = entries.next_entry().await.map_err(|e| AgentError::io(dir, e))? {
        let p = e.path();
        let kind = e.file_type().await.map_err(|e| AgentError::io(p.display().to_string(), e))?;
        if kind.is_dir() {
            tokio::fs::remove_dir_all(&p).await.map_err(|e| AgentError::io(p.display().to_string(), e))?;
        } else {
            tokio::fs::remove_file(&p).await.map_err(|e| AgentError::io(p.display().to_string(), e))?;
        }

        removed += 1;
    }

    Ok(json!({ "state": "cleared", "removed": removed }))
}

/// Issues (or, with `force`, renews) the Let's Encrypt certificate over HTTP-01.
async fn issue(spec: &SiteSpec, force: bool) -> AgentResult<String> {
    if !Path::new("/usr/bin/certbot").exists() {
        return Err(AgentError::unsupported("TLS needs Certbot on this node (App Store → Certbot)"));
    }

    let name = cert_name(spec);
    let mut args = vec![
        "certonly",
        "--webroot",
        "-w",
        ACME_ROOT,
        "--non-interactive",
        "--agree-tos",
        "--cert-name",
        &name,
        "-m",
        &spec.acme_email,
    ];

    if force {
        args.push("--force-renewal");
    }

    for d in &spec.domains {
        args.push("-d");
        args.push(d);
    }

    let out = run("certbot", &args)
        .await
        .map_err(|e| AgentError::tool(format!("certbot failed (is DNS pointing at this node?):\n{e}")))?;

    Ok(out.lines().rev().take(4).collect::<Vec<_>>().join("\n"))
}

fn cert_name(spec: &SiteSpec) -> String {
    spec.domains.first().map(|d| d.trim_start_matches("*.").to_owned()).unwrap_or_default()
}

/// Expiry of the Let's Encrypt certificate, from `certbot certificates`.
async fn certificate(spec: &SiteSpec) -> Value {
    let name = cert_name(spec);
    match run("certbot", &["certificates", "--cert-name", &name]).await {
        Ok(out) => match parse_expiry(&out) {
            Some((expiry, days)) => json!({ "expiry": expiry, "days_left": days }),
            None => json!({ "missing": true }),
        },
        Err(e) => json!({ "error": e.to_string().lines().last().unwrap_or_default() }),
    }
}

/// `Expiry Date: 2027-02-08 12:00:00+00:00 (VALID: 89 days)` → (date, 89);
/// `(INVALID: EXPIRED)` → (date, -1).
pub(crate) fn parse_expiry(out: &str) -> Option<(String, i64)> {
    let line = out.lines().find(|l| l.trim_start().starts_with("Expiry Date:"))?;
    let rest = line.trim_start().trim_start_matches("Expiry Date:").trim();
    let (date, tail) = rest.split_once(" (").unwrap_or((rest, ""));
    let days =
        if tail.contains("EXPIRED") { -1 } else { tail.split_whitespace().find_map(|w| w.parse::<i64>().ok())? };

    Some((date.trim().to_owned(), days))
}

pub(super) async fn site(action: &str, spec: &SiteSpec) -> AgentResult<Value> {
    spec.validate().map_err(AgentError::Invalid)?;

    match action {
        "apply" => {
            std::fs::create_dir_all(format!("{ACME_ROOT}/.well-known/acme-challenge"))?;
            let custom = (spec.custom_path(), Some(spec.render_custom()));
            let htpasswd = (spec.htpasswd_path(), spec.access.htpasswd());

            if spec.tls == Tls::Uploaded {
                let m = spec
                    .material
                    .as_ref()
                    .ok_or_else(|| AgentError::invalid("the uploaded certificate was not sent with the command"))?;
                let (crt, key) = spec.cert_files();
                let log = swap(&[
                    (crt, Some(m.chain_pem.clone())),
                    (key, Some(m.key_pem.clone())),
                    htpasswd,
                    (spec.site_path(), Some(spec.render(true))),
                    custom,
                ])
                .await?;

                return Ok(json!({ "state": "applied", "https": true, "log": log }));
            }

            let has_cert = Path::new(&format!("{}/fullchain.pem", spec.cert_dir())).exists();
            let tls = spec.tls == Tls::Acme;

            // HTTP first (serves the ACME challenge), then the certificate, then HTTPS.
            let mut log =
                swap(&[htpasswd, (spec.site_path(), Some(spec.render(tls && has_cert))), custom.clone()]).await?;

            if tls && !has_cert {
                if !Path::new("/usr/bin/certbot").exists() {
                    return Err(AgentError::unsupported("TLS needs Certbot on this node (App Store → Certbot)"));
                }

                log.push_str(&format!("\n{}", issue(spec, false).await?));
                log.push_str(&format!("\n{}", swap(&[(spec.site_path(), Some(spec.render(true))), custom]).await?));
            }

            Ok(json!({ "state": "applied", "https": tls, "log": log }))
        }
        "remove" => {
            let (crt, key) = spec.cert_files();
            let mut files = vec![(spec.site_path(), None), (spec.custom_path(), None), (spec.htpasswd_path(), None)];

            if spec.tls == Tls::Uploaded {
                files.extend([(crt, None), (key, None)]);
            }

            let log = swap(&files).await?;
            Ok(json!({ "state": "removed", "log": log }))
        }
        "renew" => {
            if spec.tls != Tls::Acme {
                return Err(AgentError::invalid("only Let's Encrypt certificates are renewed by Forge"));
            }

            let mut log = issue(spec, true).await?;
            let nginx = nginx_bin()?;
            run(nginx, &["-t"]).await.map_err(|e| AgentError::tool(format!("nginx -t failed after renewal:\n{e}")))?;
            reload(nginx).await?;
            log.push_str("\nnginx reloaded");
            Ok(json!({ "state": "renewed", "certificate": certificate(spec).await, "log": log }))
        }
        "status" => Ok(json!({
            "certificate": if spec.tls == Tls::Acme { certificate(spec).await } else { Value::Null },
            "state": if Path::new(&spec.site_path()).exists() { "applied" } else { "missing" },
            "config": std::fs::read_to_string(spec.site_path()).ok(),
        })),
        "clear_cache" => clear_cache(&spec.cache_path()).await,
        "access_log" => tail(&spec.access_log_path()).await,
        "error_log" => tail(&spec.error_log_path()).await,
        other => Err(AgentError::invalid(format!("unknown site action `{other}`"))),
    }
}

/// Entry points for the helper.
pub async fn site_action(action: &str, spec: &SiteSpec) -> AgentResult<Value> {
    site(action, spec).await
}
