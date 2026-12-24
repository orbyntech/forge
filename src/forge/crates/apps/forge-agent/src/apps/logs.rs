//! Following an app's logs from the journal, a file or a container.

use forge_catalog::{AppSpec, Runtime};
use serde_json::{Value, json};

use super::error::{AppsError, AppsResult};
use super::*;
use crate::error::AgentResult;

/// How long one `follow` segment runs; the console chains segments.
pub(crate) const FOLLOW_SEGMENT: std::time::Duration = std::time::Duration::from_secs(50);
pub(crate) const FOLLOW_POLL: std::time::Duration = std::time::Duration::from_secs(1);
/// Lines kept in a segment's final result (they were also streamed live).
pub(crate) const FOLLOW_KEEP: usize = 64 * 1024;

/// Streams new log lines for up to [`FOLLOW_SEGMENT`] through `emit`, polling
/// every second from `cursor`. Polling by position (journal cursor, file
/// offset, Docker timestamp) rather than holding a stream open is what keeps
/// it going across stop / start / restart: the next poll simply picks up the
/// lines of the new process, startup output included.
///
/// Returns `{cursor, lines, state}`: where to continue, and this segment's
/// lines (capped) so none are lost between segments.
pub async fn follow(spec: &AppSpec, cursor: &str, emit: &(dyn Fn(&str) + Sync)) -> AgentResult<Value> {
    Ok(follow_in(spec, cursor, emit).await?)
}

/// [`follow`] with the feature's error.
async fn follow_in(spec: &AppSpec, cursor: &str, emit: &(dyn Fn(&str) + Sync)) -> AppsResult<Value> {
    spec.validate().map_err(AppsError::Rejected)?;
    let deadline = tokio::time::Instant::now() + FOLLOW_SEGMENT;
    let mut cursor = cursor.to_owned();
    let mut kept = String::new();
    let out = |text: &str, kept: &mut String| {
        for l in text.lines().filter(|l| !l.is_empty()) {
            emit(l);

            if kept.len() < FOLLOW_KEEP {
                kept.push_str(l);
                kept.push('\n');
            }
        }
    };

    loop {
        let text = match spec.runtime {
            Runtime::Container => follow_container(spec, &mut cursor).await?,
            Runtime::Systemd if has_systemd() => follow_journal(spec, &mut cursor).await?,
            Runtime::Systemd => follow_file(spec, &mut cursor),
        };

        out(&text, &mut kept);

        if tokio::time::Instant::now() >= deadline {
            break;
        }

        tokio::time::sleep(FOLLOW_POLL).await;
    }

    let state = match spec.runtime {
        Runtime::Container => Value::Null,
        _ => json!(native_status(spec).await),
    };

    Ok(json!({ "cursor": cursor, "lines": kept, "state": state }))
}

/// systemd journal of the unit, after the cursor (first poll: last 200 lines).
pub(crate) async fn follow_journal(spec: &AppSpec, cursor: &mut String) -> AppsResult<String> {
    let unit = format!("{}.service", spec.unit());
    let mut args = vec!["-u", unit.as_str(), "--no-pager", "-o", "short-iso", "--show-cursor"];
    let after;

    if cursor.is_empty() {
        args.extend(["-n", "200"]);
    } else {
        after = format!("--after-cursor={cursor}");
        args.push(&after);
    }

    let raw = sh("journalctl", &args).await?;
    let mut lines = Vec::new();

    for l in raw.lines() {
        if let Some(c) = l.strip_prefix("-- cursor: ") {
            c.trim().clone_into(cursor);
        } else if l != "-- No entries --" {
            lines.push(l);
        }
    }

    Ok(lines.join("\n"))
}

/// Supervisor log file (nodes without systemd), from a byte offset.
pub(crate) fn follow_file(spec: &AppSpec, cursor: &mut String) -> String {
    let text = std::fs::read(log_path(spec)).unwrap_or_default();
    let mut from = cursor.parse::<usize>().unwrap_or_else(|_| {
        // First poll: about the last 200 lines.
        let nl: Vec<usize> = text.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1).collect();
        nl.len().checked_sub(201).map_or(0, |i| nl[i])
    });

    if from > text.len() {
        from = 0; // the file was truncated or replaced
    }

    *cursor = text.len().to_string();

    String::from_utf8_lossy(&text[from..]).into_owned()
}

/// Docker logs in the window since the last poll. The cursor is the end of
/// the previous window (Unix seconds); a missing container yields nothing
/// and the window waits for it to come back.
pub(crate) async fn follow_container(spec: &AppSpec, cursor: &mut String) -> AppsResult<String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let since = cursor.parse::<f64>().unwrap_or(now - 3600.0);
    let first = cursor.is_empty();

    let quick = std::time::Duration::from_secs(15);

    let Some(container) = current_container(std::path::Path::new(crate::docker::SOCKET), spec, quick).await? else {
        return Ok(String::new());
    };

    match crate::docker::logs_window(&container, since, now).await? {
        Some(text) => {
            *cursor = format!("{now:.6}");

            if first {
                let lines: Vec<&str> = text.lines().collect();
                return Ok(lines[lines.len().saturating_sub(200)..].join("\n"));
            }

            Ok(text)
        }
        None => Ok(String::new()),
    }
}

pub(crate) async fn native_logs(spec: &AppSpec, tail: u32) -> String {
    let n = tail.clamp(1, 5000).to_string();

    if has_systemd() {
        sh(
            "journalctl",
            &["-u", &format!("{}.service", spec.systemd_unit()), "-n", &n, "--no-pager", "-o", "short-iso"],
        )
        .await
        .unwrap_or_else(|e| e.to_string())
    } else {
        let text = std::fs::read_to_string(log_path(spec)).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(tail as usize)..].join("\n")
    }
}
