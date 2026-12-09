//! Silences as the server returns them, and their table.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::bodies::Scope;
use super::commands::State;
use crate::Global;
use crate::commands::alerts::notify::Severity;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};

/// A silence as the server returns it (the fields the table needs).
#[derive(Deserialize, Debug, Clone)]
pub struct SilenceView {
    pub id: String,
    pub state: State,
    pub scope: Scope,
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default)]
    pub min_severity: Option<Severity>,
    #[serde(default)]
    pub max_severity: Option<Severity>,
    pub starts_at: i64,
    pub ends_at: i64,
    pub reason: String,
}

/// One table row.
#[derive(Serialize, Debug)]
pub(super) struct SilenceRow {
    pub(super) id: String,
    pub(super) state: &'static str,
    pub(super) scope: String,
    pub(super) rules: String,
    pub(super) severity: String,
    pub(super) starts_at: i64,
    pub(super) ends_at: i64,
    pub(super) reason: String,
}

pub(super) const SILENCE_COLS: &[Col] = &[
    ("ID", "/id"),
    ("STATE", "/state"),
    ("SCOPE", "/scope"),
    ("RULES", "/rules"),
    ("SEVERITY", "/severity"),
    ("STARTS", "/starts_at"),
    ("ENDS", "/ends_at"),
    ("REASON", "/reason"),
];

fn sev(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Major => "major",
        Severity::Critical => "critical",
    }
}

pub(super) fn severity_text(min: Option<Severity>, max: Option<Severity>) -> String {
    match (min, max) {
        (None, None) => "any".to_owned(),
        (Some(a), None) => format!("{} and worse", sev(a)),
        (None, Some(b)) => format!("{} and milder", sev(b)),
        (Some(a), Some(b)) if a == b => sev(a).to_owned(),
        (Some(a), Some(b)) => format!("{} to {}", sev(a), sev(b)),
    }
}

impl From<SilenceView> for SilenceRow {
    fn from(v: SilenceView) -> Self {
        Self {
            rules: if v.rules.is_empty() { "all".to_owned() } else { v.rules.join(", ") },
            severity: severity_text(v.min_severity, v.max_severity),
            scope: v.scope.text(),
            state: v.state.as_str(),
            id: v.id,
            starts_at: v.starts_at,
            ends_at: v.ends_at,
            reason: v.reason,
        }
    }
}

pub(super) fn row_of(v: &Value) -> Result<SilenceRow> {
    SilenceView::deserialize(v).map(SilenceRow::from).map_err(|e| {
        CliError::new(Exit::General, format!("a silence has a value this CLI does not know ({e}); update the CLI"))
            .with_code("unknown_value")
    })
}

pub(super) fn show_one(g: &Global, v: &Value) -> Result<()> {
    if g.output.is_machine() {
        out::result(g.output, v, None);
    } else {
        // Fail early on a shape this CLI does not know, then show every field.
        row_of(v)?;
        out::result(g.output, v, None);
    }

    Ok(())
}
