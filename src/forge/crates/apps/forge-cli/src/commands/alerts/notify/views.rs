//! Table and detail views of channels, policies and deliveries.

use serde_json::{Value, json};

use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};

pub(crate) const CHANNEL_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("KIND", "/kind"),
    ("ENABLED", "/enabled"),
    ("TARGET", "/target"),
    ("SECRET ITEM", "/secret_item"),
];

pub(crate) const POLICY_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("ENABLED", "/enabled"),
    ("MIN SEVERITY", "/min_severity"),
    ("EVENTS", "/events"),
    ("CHANNELS", "/channel_names"),
    ("REPEAT (S)", "/repeat_interval_secs"),
];

pub(crate) const DELIVERY_COLS: &[Col] = &[
    ("ID", "/id"),
    ("STATUS", "/status"),
    ("EVENT", "/event"),
    ("CHANNEL", "/channel_name"),
    ("ALARM", "/alarm_title"),
    ("ATTEMPTS", "/attempt_count"),
    ("HTTP", "/last_http_status"),
    ("ERROR", "/last_error"),
    ("CREATED", "/created_at"),
];

pub(crate) const ATTEMPT_COLS: &[Col] = &[
    ("NUMBER", "/number"),
    ("AT", "/at"),
    ("OK", "/ok"),
    ("HTTP", "/http_status"),
    ("ERROR", "/error"),
    ("DURATION (MS)", "/duration_ms"),
];

/// A policy list row: the policy plus its channels' names as one cell (the
/// id of a channel that is not in `channels`).
pub(crate) fn policy_row(policy: &Value, channels: &Value) -> Value {
    let names: Vec<&str> = policy["channels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|id| {
            channels
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["id"] == id)
                .and_then(|c| c["name"].as_str())
                .unwrap_or(id)
        })
        .collect();
    let mut row = policy.clone();
    row["channel_names"] = json!(names.join(", "));

    row
}

/// A delivery with its attempts, for people: the delivery's fields, then
/// one table row per attempt.
pub(crate) fn delivery_text(view: &Value) -> String {
    let mut delivery = view.clone();
    let attempts = delivery.as_object_mut().and_then(|d| d.remove("attempts")).unwrap_or(Value::Null);
    let mut text = out::render_human(&delivery, None);

    if attempts.as_array().is_some_and(|a| !a.is_empty()) {
        text.push_str("attempts:\n");

        for line in out::render_human(&attempts, Some(ATTEMPT_COLS)).lines() {
            text.push_str("  ");
            text.push_str(line);
            text.push('\n');
        }
    }

    text
}

pub(crate) fn show_delivery(g: &Global, view: &Value) {
    if g.output.is_machine() {
        out::result(g.output, view, None);
    } else {
        out::emit(&delivery_text(view));
    }
}

/// Whether a test delivery reached the receiver; otherwise the error the
/// command ends with (exit 10), naming the status and the failure class.
pub fn test_outcome(channel: &str, view: &Value) -> Result<()> {
    let status = view["status"].as_str().unwrap_or("unknown");
    if status == "sent" {
        return Ok(());
    }

    let mut why = format!("status {status}");

    if let Some(code) = view["last_http_status"].as_u64() {
        let proto = if view["last_error"] == "smtp_reply" { "SMTP" } else { "HTTP" };
        why.push_str(&format!(", {proto} {code}"));
    }

    if let Some(class) = view["last_error"].as_str() {
        why.push_str(&format!(", error {class}"));
    }

    Err(CliError::new(
        Exit::JobFailed,
        format!(
            "the test message to channel {channel} was not delivered ({why}); see `forge alerts deliveries show {}`",
            view["id"].as_str().unwrap_or("<id>")
        ),
    )
    .with_code("delivery_failed"))
}
