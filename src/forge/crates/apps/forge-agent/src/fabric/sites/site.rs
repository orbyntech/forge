//! Site actions: apply, remove, logs, cache, certificates.

use std::path::Path;

use forge_catalog::SiteSpec;
use forge_catalog::sites::{ACME_ROOT, QueryLogging, Tls, secret_keys_in};
use serde_json::{Value, json};

use super::certificate::*;
use super::nginx::*;
use super::outside_certs::{RENEWAL_DIR, outside_certificates};
use super::unknown::*;
use crate::error::AgentResult;
use crate::fabric::error::{FabricError, FabricResult};

/// The last lines (at most 1000 and 512 KiB) of one of the endpoint's own
/// log files, and the file's size. Only the paths derived from the
/// endpoint's validated name are read.
pub(super) async fn tail(path: &str) -> FabricResult<Value> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    const MAX: u64 = 512 * 1024;

    let mut f = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(json!({ "path": path, "size": 0, "log": "", "missing": true }));
        }
        Err(e) => return Err(FabricError::file(path, e)),
    };

    let size = f.metadata().await.map_err(|e| FabricError::file(path, e))?.len();
    f.seek(std::io::SeekFrom::Start(size.saturating_sub(MAX))).await.map_err(|e| FabricError::file(path, e))?;
    let mut buf = Vec::new();
    f.take(MAX).read_to_end(&mut buf).await.map_err(|e| FabricError::file(path, e))?;
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().collect();

    // A cut-off first line is dropped when the read started mid-file.
    let skip = usize::from(size > MAX && lines.len() > 1);
    let from = lines.len().saturating_sub(1000).max(skip);

    Ok(json!({ "path": path, "size": size, "log": lines[from..].join("\n") }))
}

/// Empties the endpoint's cache directory (nginx keeps serving; entries are
/// fetched again from the upstreams).
pub(super) async fn clear_cache(dir: &str) -> FabricResult<Value> {
    let mut removed = 0u64;

    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({ "state": "cleared", "removed": 0 })),
        Err(e) => return Err(FabricError::file(dir, e)),
    };

    while let Some(e) = entries.next_entry().await.map_err(|e| FabricError::file(dir, e))? {
        let p = e.path();
        let kind = e.file_type().await.map_err(|e| FabricError::file(p.display().to_string(), e))?;
        if kind.is_dir() {
            tokio::fs::remove_dir_all(&p).await.map_err(|e| FabricError::file(p.display().to_string(), e))?;
        } else {
            tokio::fs::remove_file(&p).await.map_err(|e| FabricError::file(p.display().to_string(), e))?;
        }

        removed += 1;
    }

    Ok(json!({ "state": "cleared", "removed": removed }))
}

/// The keys of secrets the end of the site's access log holds in clear, for
/// a site that logs whole queries.
async fn secrets_in_log(spec: &SiteSpec) -> Vec<&'static str> {
    if spec.access_log == "off" || spec.access_log_query != QueryLogging::Full {
        return Vec::new();
    }

    // A log nobody can read says nothing.
    match tail(&spec.access_log_path()).await {
        Ok(v) => v["log"].as_str().map(secret_keys_in).unwrap_or_else(Vec::new),
        Err(_) => Vec::new(),
    }
}

/// What an apply tells the operator besides that it worked.
async fn warnings(spec: &SiteSpec) -> Vec<String> {
    let mut out = outside_certificates(Path::new(RENEWAL_DIR), spec).await;
    out.extend(spec.custom_warnings());
    let keys = secrets_in_log(spec).await;

    if !keys.is_empty() {
        out.push(format!(
            "the access log holds the values of {} in clear; set \"Query strings in the access log\" to \"Masked\"",
            keys.join(", ")
        ));
    }

    out
}

/// Gives a site that is served over HTTP its certificate, or the one it has
/// the names added since. Returns the log and what the operator should know.
async fn secure(spec: &SiteSpec, has_cert: bool) -> FabricResult<(String, Option<String>)> {
    if !has_cert {
        let issued = issue(spec, false).await?;
        let https = [(spec.site_path(), Some(rendered(spec, true)?)), (spec.custom_path(), Some(spec.render_custom()))];

        return Ok((format!("\n{issued}\n{}", swap(&https).await?), None));
    }

    // A domain was added since: the names already served keep working.
    let done = extend(spec).await?;

    if !done.changed {
        return Ok((String::new(), done.warning));
    }

    reload(nginx_bin()?).await?;

    Ok((format!("\n{}", done.log), done.warning))
}

pub(super) async fn site(action: &str, spec: &SiteSpec) -> FabricResult<Value> {
    spec.validate().map_err(FabricError::Rejected)?;

    match action {
        "apply" => {
            check_default(spec).await?;
            let mut warnings = warnings(spec).await;
            std::fs::create_dir_all(format!("{ACME_ROOT}/.well-known/acme-challenge"))?;
            let custom = (spec.custom_path(), Some(spec.render_custom()));
            let mut first = vec![(spec.htpasswd_path(), spec.access.htpasswd()), (spec.page_path(), spec.page())];
            first.extend(make_room(spec, false));

            if spec.tls == Tls::Uploaded {
                let m = spec.material.as_ref().ok_or(FabricError::NoUploadedCertificate)?;
                let (crt, key) = spec.cert_files();
                first.extend([
                    (crt, Some(m.chain_pem.clone())),
                    (key, Some(m.key_pem.clone())),
                    (spec.site_path(), Some(rendered(spec, true)?)),
                    custom,
                ]);
                let log = swap(&first).await?;
                warnings.extend(refuse_unknown().await);

                return Ok(json!({ "state": "applied", "https": true, "log": log, "warnings": warnings }));
            }

            let has_cert = Path::new(&spec.cert_files().0).exists();
            let tls = spec.tls == Tls::Acme;

            // HTTP first (serves the ACME challenge), then the certificate, then HTTPS.
            first.extend([(spec.site_path(), Some(rendered(spec, tls && has_cert)?)), custom]);
            let mut log = swap(&first).await?;

            let secured = if tls { secure(spec, has_cert).await } else { Ok(Default::default()) };

            // Without a certificate the site stays, over HTTP: it must not
            // answer unknown names either.
            let unknown = refuse_unknown().await;

            let (more, warning) = secured.inspect_err(|_| {
                if let Some(w) = &unknown {
                    tracing::warn!(site = %spec.name, "{w}");
                }
            })?;

            log.push_str(&more);
            warnings.extend(warning);
            warnings.extend(unknown);
            let cert = if tls { certificate(spec) } else { Value::Null };

            Ok(json!({ "state": "applied", "https": tls, "log": log, "warnings": warnings, "certificate": cert }))
        }
        "remove" => {
            let (crt, key) = spec.cert_files();
            let paths = [spec.site_path(), spec.custom_path(), spec.htpasswd_path(), spec.page_path()];
            let mut files: Vec<Change> = paths.into_iter().map(|p| (p, None)).collect();
            files.extend(make_room(spec, true));

            if spec.tls == Tls::Uploaded {
                files.extend([(crt, None), (key, None)]);
            }

            let log = swap(&files).await?;
            forget_refusal(spec);
            let warnings: Vec<String> = refuse_unknown().await.into_iter().collect();

            Ok(json!({ "state": "removed", "log": log, "warnings": warnings }))
        }
        "renew" => {
            if spec.tls != Tls::Acme {
                return Err(FabricError::NotAcme);
            }

            let mut log = issue(spec, true).await?;
            forget_refusal(spec);
            let nginx = nginx_bin()?;
            run(nginx, &["-t"]).await.map_err(|e| FabricError::NginxTestAfterRenewal(Box::new(e)))?;
            reload(nginx).await?;
            log.push_str("\nnginx reloaded");
            Ok(json!({ "state": "renewed", "certificate": certificate(spec), "log": log }))
        }
        "status" => Ok(json!({
            "certificate": if spec.tls == Tls::Acme { certificate(spec) } else { Value::Null },
            "state": if Path::new(&spec.site_path()).exists() { "applied" } else { "missing" },
            "config": std::fs::read_to_string(spec.site_path()).ok(),
            "log_secrets": secrets_in_log(spec).await,
        })),
        "clear_cache" => clear_cache(&spec.cache_path()).await,
        "access_log" => tail(&spec.access_log_path()).await,
        "error_log" => tail(&spec.error_log_path()).await,
        other => Err(FabricError::UnknownSiteAction { action: other.to_owned() }),
    }
}

/// Entry points for the helper.
pub async fn site_action(action: &str, spec: &SiteSpec) -> AgentResult<Value> {
    Ok(site(action, spec).await?)
}
