//! journald output of native services (issue 5): the root helper follows
//! the journal of every deployed systemd service on the node, Forge's own
//! `forge-app-…` units and adopted units (D-186), and only those. Lines go
//! into the container telemetry buffer under the id `unit:<unit>` with the
//! service's `forge.app` label, so they reach the analytics worker the way
//! container output does; the worker marks them `journal`.

use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::Duration;

use forge_catalog::{AppSpec, Runtime};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::error::{AgentError, AgentResult};
use crate::telemetry::container_telemetry::{Labels, Line, LogApps, Meta, Stream};

/// Where deployed service specs live on the node.
const SPECS_DIR: &str = "/etc/forge/apps";
/// How often the unit set is checked for new or removed services.
const RESCAN: Duration = Duration::from_secs(60);
/// The id prefix that marks a journal line in the container pipeline.
pub const UNIT_PREFIX: &str = forge_core::logs::JOURNAL_PREFIX;

/// The systemd units of deployed native services: unit file name to the
/// service's `forge.app` label (`<environment>/<name>`).
#[must_use]
pub fn deployed_units(dir: &std::path::Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();

    // A unit two services claim (one adopted twice, or colliding names) is
    // followed for neither, so one service never gets another's journal.
    let mut shared = std::collections::BTreeSet::new();
    let Ok(envs) = std::fs::read_dir(dir) else { return out };

    for env in envs.flatten() {
        let Ok(files) = std::fs::read_dir(env.path()) else { continue };

        for f in files.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json")) {
            let Ok(text) = std::fs::read_to_string(f.path()) else { continue };
            let Ok(spec) = serde_json::from_str::<AppSpec>(&text) else { continue };

            if spec.runtime == Runtime::Systemd {
                let unit = format!("{}.service", spec.systemd_unit());
                let label = format!("{}/{}", spec.environment, spec.name);

                if out.get(&unit).is_some_and(|l| *l != label) {
                    shared.insert(unit.clone());
                }

                out.insert(unit, label);
            }
        }
    }

    out.retain(|unit, _| !shared.contains(unit));

    out
}

/// One `journalctl -o json` entry as a line, when it belongs to `units`.
/// Priorities 0–4 (emergency … warning) count as stderr, the rest stdout;
/// the line's own prefix can still give a closer level.
#[must_use]
pub fn line_of(entry: &Value, units: &BTreeMap<String, String>) -> Option<Line> {
    let unit = entry.get("_SYSTEMD_UNIT")?.as_str()?;
    let label = units.get(unit)?;
    let ts_us: i64 = entry.get("__REALTIME_TIMESTAMP")?.as_str()?.parse().ok()?;

    // MESSAGE is a string, or an array of bytes when it is not valid UTF-8.
    let message = match entry.get("MESSAGE")? {
        Value::String(s) => s.clone(),
        Value::Array(bytes) => {
            let b: Vec<u8> = bytes.iter().filter_map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok())).collect();
            String::from_utf8_lossy(&b).into_owned()
        }
        _ => return None,
    };

    let priority: u8 = entry.get("PRIORITY").and_then(Value::as_str).and_then(|p| p.parse().ok()).unwrap_or(6);

    Some(Line {
        container: Meta {
            id: format!("{UNIT_PREFIX}{}", unit.trim_end_matches(".service")),
            name: unit.trim_end_matches(".service").to_owned(),
            image: String::new(),
            labels: Labels { forge_app: label.clone(), ..Labels::default() },
        },
        stream: if priority <= 4 { Stream::Stderr } else { Stream::Stdout },
        ts_ns: ts_us.saturating_mul(1000),
        line: message,
    })
}

/// The deployed units whose service is marked for log collection.
#[must_use]
pub fn wanted_units(dir: &std::path::Path, apps: &LogApps) -> BTreeMap<String, String> {
    let mut units = deployed_units(dir);
    units.retain(|_, app| crate::telemetry::container_telemetry::logs_wanted(app, apps));

    units
}

/// [`wanted_units`] of [`SPECS_DIR`], read on a blocking thread.
async fn scan_units(apps: &LogApps) -> BTreeMap<String, String> {
    let apps = apps.clone();

    tokio::task::spawn_blocking(move || wanted_units(std::path::Path::new(SPECS_DIR), &apps))
        .await
        // A scan that panicked follows nothing until the next one.
        .unwrap_or_default()
}

/// Follows the journal of the deployed units until aborted, restarting
/// `journalctl` when the unit set changes. `resume` gives where a unit's
/// lines resume (ns); the buffer drops lines at or before it.
pub async fn run(apps: LogApps, push: impl Fn(Line) + Send + Sync, resume: impl Fn(&str) -> Option<i64> + Send + Sync) {
    loop {
        let units = scan_units(&apps).await;

        if units.is_empty() {
            tokio::time::sleep(RESCAN).await;
            continue;
        }

        let since = units
            .keys()
            .filter_map(|u| resume(&format!("{UNIT_PREFIX}{}", u.trim_end_matches(".service"))))
            .min()
            .map(|ns| ns / 1_000_000_000);

        if let Err(e) = follow(&units, since, &apps, &push).await {
            eprintln!("forge-agent-helper: journal: {e}");
            tokio::time::sleep(RESCAN).await;
        }
    }
}

/// One `journalctl -f` run over `units`, ended after [`RESCAN`] when the
/// unit set changed.
async fn follow(
    units: &BTreeMap<String, String>,
    since: Option<i64>,
    apps: &LogApps,
    push: &impl Fn(Line),
) -> AgentResult<()> {
    let mut cmd = Command::new("journalctl");
    cmd.args(["--follow", "--output=json", "--no-pager"]);

    // Lines already stored are dropped by the buffer; without a position,
    // start from now.
    match since {
        Some(s) => cmd.arg(format!("--since=@{s}")),
        None => cmd.arg("--lines=0"),
    };

    for u in units.keys() {
        cmd.arg(format!("--unit={u}"));
    }

    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(AgentError::from)?;
    let stdout = child.stdout.take().ok_or_else(|| AgentError::failed("journalctl has no output"))?;
    let mut lines = BufReader::new(stdout).lines();
    let mut check = tokio::time::interval(RESCAN);
    check.tick().await;

    loop {
        tokio::select! {
            l = lines.next_line() => match l {
                Ok(Some(text)) => {
                    if let Ok(entry) = serde_json::from_str::<Value>(&text)
                        && let Some(line) = line_of(&entry, units)
                    {
                        push(line);
                    }
                }
                Ok(None) => return Err(AgentError::failed("journalctl stopped")),
                Err(e) => return Err(e.into()),
            },
            _ = check.tick() => {
                if scan_units(apps).await != *units {
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_entries_of_deployed_units_become_lines() {
        let units = BTreeMap::from([
            ("forge-app-prod-api.service".to_owned(), "prod/api".to_owned()),
            ("postgresql.service".to_owned(), "prod/db".to_owned()),
        ]);
        let e = serde_json::json!({
            "_SYSTEMD_UNIT": "forge-app-prod-api.service", "__REALTIME_TIMESTAMP": "1700000000123456",
            "PRIORITY": "3", "MESSAGE": "boom",
        });
        let l = line_of(&e, &units).unwrap();

        assert_eq!(
            (l.container.id.as_str(), l.container.labels.forge_app.as_str()),
            ("unit:forge-app-prod-api", "prod/api")
        );
        assert_eq!((l.stream, l.ts_ns, l.line.as_str()), (Stream::Stderr, 1_700_000_000_123_456_000, "boom"));

        let bytes = serde_json::json!({
            "_SYSTEMD_UNIT": "postgresql.service", "__REALTIME_TIMESTAMP": "1", "MESSAGE": [104, 105],
        });
        let l = line_of(&bytes, &units).unwrap();
        assert_eq!((l.line.as_str(), l.stream), ("hi", Stream::Stdout));

        let other = serde_json::json!({ "_SYSTEMD_UNIT": "sshd.service", "__REALTIME_TIMESTAMP": "1", "MESSAGE": "x" });
        assert!(line_of(&other, &units).is_none(), "only deployed units");
    }

    #[test]
    fn deployed_units_come_from_the_spec_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("prod")).unwrap();
        let native = serde_json::json!({
            "environment": "prod", "name": "api", "runtime": "systemd", "command": "python3 app.py",
        });
        let adopted = serde_json::json!({
            "environment": "prod", "name": "db", "runtime": "systemd", "adopted_unit": "postgresql.service",
        });
        let container =
            serde_json::json!({ "environment": "prod", "name": "web", "runtime": "container", "image": "nginx" });
        std::fs::write(dir.path().join("prod/api.json"), native.to_string()).unwrap();
        std::fs::write(dir.path().join("prod/db.json"), adopted.to_string()).unwrap();
        std::fs::write(dir.path().join("prod/web.json"), container.to_string()).unwrap();

        // Another environment's service claims the same adopted unit.
        std::fs::create_dir_all(dir.path().join("test")).unwrap();
        let again = serde_json::json!({
            "environment": "test", "name": "db", "runtime": "systemd", "adopted_unit": "postgresql.service",
        });
        std::fs::write(dir.path().join("test/db.json"), again.to_string()).unwrap();

        let units = deployed_units(dir.path());
        assert!(!units.contains_key("postgresql.service"), "a shared unit belongs to neither: {units:?}");
        assert_eq!(units.get("forge-app-prod-api.service").map(String::as_str), Some("prod/api"));
        assert_eq!(units.len(), 1, "containers have no unit: {units:?}");

        let no_adopted = BTreeMap::new();
        let marked = crate::telemetry::container_telemetry::log_apps(Some(&["prod/api".to_owned()]), &no_adopted);
        assert_eq!(wanted_units(dir.path(), &marked).len(), 1);
        let none = crate::telemetry::container_telemetry::log_apps(Some(&["prod/other".to_owned()]), &no_adopted);
        assert!(wanted_units(dir.path(), &none).is_empty(), "only marked services");
    }
}
