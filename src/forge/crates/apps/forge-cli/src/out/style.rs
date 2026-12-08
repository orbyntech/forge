//! ANSI styles: colouring status words, headers and the error prefix.

use super::settings;

pub(super) const BOLD: &str = "\x1b[1m";
pub(super) const DIM: &str = "\x1b[2m";
pub(super) const RED: &str = "\x1b[31m";
pub(super) const GREEN: &str = "\x1b[32m";
pub(super) const YELLOW: &str = "\x1b[33m";
pub(super) const CYAN: &str = "\x1b[36m";
pub(super) const RESET: &str = "\x1b[0m";

pub(super) fn paint(on: bool, style: &str, s: &str) -> String {
    if on && !s.is_empty() { format!("{style}{s}{RESET}") } else { s.to_owned() }
}

/// Colour of a status word, if it is one.
#[must_use]
pub fn status_style(word: &str) -> Option<&'static str> {
    match word.to_ascii_lowercase().as_str() {
        "online" | "succeeded" | "success" | "ok" | "active" | "deployed" | "healthy" | "enabled" | "applied"
        | "ready" | "up" | "connected" | "passing" | "valid" | "issued" | "installed" | "live" => Some(GREEN),
        "pending" | "queued" | "running" | "deploying" | "starting" | "stopping" | "updating" | "in_progress"
        | "degraded" | "warning" | "warn" | "waiting" | "inactive" | "stale" | "paused" | "expiring" => Some(YELLOW),
        "offline" | "failed" | "failure" | "denied" | "error" | "cancelled" | "canceled" | "revoked" | "unhealthy"
        | "critical" | "down" | "expired" | "broken" | "unreachable" | "firing" => Some(RED),
        _ => None,
    }
}

/// Keys whose values are status words.
pub(super) fn is_status_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(k.as_str(), "status" | "state" | "outcome" | "health" | "result" | "phase" | "severity" | "ok")
        || k.ends_with("_status")
        || k.ends_with("_state")
}

/// Red `error:` (on stderr's terminal).
#[must_use]
pub fn error_prefix() -> String {
    paint(settings().color_err, &format!("{BOLD}{RED}"), "error:")
}
