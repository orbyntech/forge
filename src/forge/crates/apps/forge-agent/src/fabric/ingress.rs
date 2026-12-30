//! Cluster ingress: the global Nginx config and keepalived (root, inside
//! `forge-agent-helper`).

use std::path::Path;

use forge_catalog::ingress::{
    GLOBAL_CONF, IngressOp, KEEPALIVED_CONF, NginxSettings, PROFILE_SETTINGS, give_back, take_over,
    with_worker_connections,
};
use serde_json::{Value, json};

use super::error::{FabricError, FabricResult};
use crate::error::AgentResult;
use crate::fabric::sites::{nginx_bin, refuse_unknown, run, sites_of_others, sites_with, swap};

const MAIN_CONF: &str = "/etc/nginx/nginx.conf";

fn write_or_remove(path: &str, content: Option<&str>) -> FabricResult<()> {
    match content {
        Some(c) => {
            if let Some(dir) = Path::new(path).parent() {
                std::fs::create_dir_all(dir).map_err(|e| FabricError::file(dir.display().to_string(), e))?;
            }

            std::fs::write(path, c).map_err(|e| FabricError::file(path, e))
        }
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(FabricError::file(path, e)),
            _ => Ok(()),
        },
    }
}

async fn service(action: &str, name: &str) -> FabricResult<()> {
    if Path::new("/run/systemd/system").is_dir() {
        run("systemctl", &[action, name]).await.map(|_| ())
    } else {
        // Containers / non-systemd hosts: best effort with the daemon itself.
        match action {
            "stop" | "disable" => run("pkill", &["-x", name]).await.map(|_| ()),
            _ => {
                let _ = run("pkill", &["-HUP", "-x", name]).await;
                if run("pgrep", &["-x", name]).await.is_err() { run(name, &[]).await.map(|_| ()) } else { Ok(()) }
            }
        }
    }
}

/// `nginx.conf` with the settings that have no other place, and a warning
/// when it cannot take them. Lines of the distribution that ours replace are
/// kept as comments.
fn main_conf(main: &str, settings: &NginxSettings) -> (String, Option<String>) {
    let own = take_over(&give_back(main), &settings.directives());

    match with_worker_connections(&own, settings.worker_connections) {
        Some(text) => (text, None),
        None => {
            let warning = format!(
                "{MAIN_CONF} is not written the usual way: set `worker_connections {}` in its events block yourself",
                settings.worker_connections
            );

            (own, Some(warning))
        }
    }
}

async fn apply(settings: &NginxSettings, keepalived: Option<String>) -> FabricResult<Value> {
    let main = std::fs::read_to_string(MAIN_CONF).map_err(|e| FabricError::file(MAIN_CONF, e))?;
    let (main, warning) = main_conf(&main, settings);
    let mut warnings: Vec<String> = warning.into_iter().collect();
    let kept =
        serde_json::to_string(settings).map_err(|e| FabricError::file(PROFILE_SETTINGS, std::io::Error::other(e)))?;

    // Each site of Forge carries the settings itself: other sites on this
    // node keep their own (D-355).
    let mut files = vec![
        (MAIN_CONF.to_owned(), Some(main)),
        (GLOBAL_CONF.to_owned(), Some(settings.render())),
        (PROFILE_SETTINGS.to_owned(), Some(kept)),
    ];
    files.extend(sites_with(Some(settings))?);

    for dir in [GLOBAL_CONF, PROFILE_SETTINGS].iter().filter_map(|p| Path::new(p).parent()) {
        std::fs::create_dir_all(dir).map_err(|e| FabricError::file(dir.display().to_string(), e))?;
    }

    swap(&files).await?;
    warnings.extend(refuse_unknown().await);
    let mut ka = Value::Null;

    if let Some(conf) = keepalived {
        if !Path::new("/usr/sbin/keepalived").exists() {
            return Err(FabricError::NoKeepalived);
        }

        write_or_remove(KEEPALIVED_CONF, Some(&conf))?;
        service("enable", "keepalived").await.ok();
        service("restart", "keepalived").await?;
        ka = json!("configured");
    }

    Ok(json!({ "nginx": "applied", "keepalived": ka, "warnings": warnings }))
}

async fn remove() -> FabricResult<Value> {
    let mut files = sites_with(None)?;
    files.extend([(GLOBAL_CONF.to_owned(), None), (PROFILE_SETTINGS.to_owned(), None)]);

    if let Ok(main) = std::fs::read_to_string(MAIN_CONF)
        && give_back(&main) != main
    {
        files.push((MAIN_CONF.to_owned(), Some(give_back(&main))));
    }

    // Without Nginx only the files are left to remove.
    if nginx_bin().is_ok() {
        match swap(&files).await {
            // The files are gone and correct; a stopped Nginx reads them when it starts.
            Err(e) if !matches!(e, FabricError::NginxTestFailed(_)) => {
                tracing::warn!(error = %e, "Nginx was not reloaded after the profile was removed");
            }
            done => {
                done?;
            }
        }
    } else {
        for (path, content) in &files {
            write_or_remove(path, content.as_deref())?;
        }
    }

    if Path::new(KEEPALIVED_CONF).exists()
        && std::fs::read_to_string(KEEPALIVED_CONF).is_ok_and(|c| c.contains("Managed by Orbyn Forge"))
    {
        service("stop", "keepalived").await.ok();
        write_or_remove(KEEPALIVED_CONF, None)?;
    }

    Ok(json!({ "removed": true }))
}

async fn status(vips: &[String]) -> Value {
    let nginx_running = run("pgrep", &["-x", "nginx"]).await.is_ok();
    let nginx_installed = nginx_bin().is_ok();
    let ka_running = run("pgrep", &["-x", "keepalived"]).await.is_ok();
    let addrs = run("ip", &["-o", "addr"]).await.unwrap_or_default();
    let held: Vec<&String> = vips
        .iter()
        .filter(|v| {
            let ip = v.split('/').next().unwrap_or(v);
            addrs.split_whitespace().any(|w| w.split('/').next() == Some(ip))
        })
        .collect();

    json!({
        "nginx": if nginx_running { "running" } else if nginx_installed { "stopped" } else { "not-installed" },
        "global_config": Path::new(GLOBAL_CONF).exists(),
        // Written before the settings moved into Forge's own sites: it still
        // changes those of others until the profile is applied again.
        "outdated": Path::new(GLOBAL_CONF).exists() && !Path::new(PROFILE_SETTINGS).exists(),
        "other_sites": sites_of_others().await,
        "keepalived": if ka_running { "running" } else if Path::new("/usr/sbin/keepalived").exists() { "stopped" } else { "not-installed" },
        "vips_held": held,
        "traffic": traffic_snapshot().map_or(Value::Null, |t| serde_json::to_value(t).unwrap_or(Value::Null)),
    })
}

/// Throughput per endpoint and upstream over the last minute, from the end
/// of the traffic log (at most 2 MB is read).
/// `None` when this node is not an edge (no traffic log, or idle for 10 minutes).
#[must_use]
pub fn traffic_snapshot() -> Option<std::collections::BTreeMap<String, forge_catalog::ingress::SiteTraffic>> {
    use std::io::{Read, Seek, SeekFrom};
    const WINDOW: f64 = 60.0;
    const MAX: u64 = 2 * 1024 * 1024;
    let mut f = std::fs::File::open(forge_catalog::ingress::TRAFFIC_LOG).ok()?;
    let meta = f.metadata().ok()?;
    let len = meta.len();

    // Skip the read when nothing was logged recently.
    if meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() > 600) {
        return Some(std::collections::BTreeMap::new());
    }

    f.seek(SeekFrom::Start(len.saturating_sub(MAX))).ok()?;
    let mut buf = Vec::new();
    f.take(MAX).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);

    // Skip a partial first line when we started mid-file.
    let text = if len > MAX { text.split_once('\n').map_or("", |(_, r)| r) } else { &text };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());

    Some(forge_catalog::ingress::traffic(text, now, WINDOW))
}

pub async fn run_op(op: &IngressOp) -> AgentResult<Value> {
    Ok(ingress_op(op).await?)
}

async fn ingress_op(op: &IngressOp) -> FabricResult<Value> {
    op.validate().map_err(FabricError::Rejected)?;

    match op {
        IngressOp::Apply { nginx, keepalived } => {
            let ka = keepalived.as_ref().and_then(|k| k.spec.render_keepalived(k.index, &k.auth));
            apply(nginx, ka).await
        }
        IngressOp::Remove => remove().await,
        IngressOp::Status { vips } => Ok(status(vips).await),
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::*;
    #[cfg(unix)]
    use crate::error::seen;

    /// The kinds of an ingress refusal and a failed file write, as the
    /// helper reports them.
    #[cfg(unix)]
    #[tokio::test]
    async fn failure_kinds_are_pinned() {
        let op = IngressOp::Status { vips: vec!["not an address".into()] };
        let why = op.validate().unwrap_err();
        assert_eq!(seen(run_op(&op).await.unwrap_err()), ("Invalid", why));

        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("f");
        std::fs::write(&file, "x").unwrap();
        let below = file.join("conf");
        let not_dir = std::io::Error::from_raw_os_error(20);
        let exists = std::io::Error::from_raw_os_error(17);
        let e = write_or_remove(&below.display().to_string(), Some("x")).unwrap_err();
        assert_eq!(seen(e), ("IoAt", format!("{}: {exists}", file.display())));
        let e = write_or_remove(&below.display().to_string(), None).unwrap_err();
        assert_eq!(seen(e), ("IoAt", format!("{}: {not_dir}", below.display())));
    }
}
