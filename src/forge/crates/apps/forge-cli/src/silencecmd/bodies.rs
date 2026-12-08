//! The request bodies of a new silence and of an extension.

use serde::{Deserialize, Serialize};

use super::commands::{CreateFlags, ExtendFlags};
use super::parse::{parse_duration, parse_time};
use crate::error::{CliError, Result};
use crate::notifycmd::Severity;

/// Which alarms a silence covers, as the API spells it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scope {
    Workspace,
    Cluster { id: String },
    Environment { id: String },
    Servers { ids: Vec<String> },
    Services { ids: Vec<String> },
}

impl Scope {
    pub(super) fn text(&self) -> String {
        match self {
            Self::Workspace => "workspace".to_owned(),
            Self::Cluster { id } => format!("cluster {id}"),
            Self::Environment { id } => format!("environment {id}"),
            Self::Servers { ids } => format!("nodes {}", ids.join(", ")),
            Self::Services { ids } => format!("apps {}", ids.join(", ")),
        }
    }
}

/// The body of `POST /silences`.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct SilenceBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    pub scope: Scope,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_severity: Option<Severity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_severity: Option<Severity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u64>,
    pub reason: String,
}

/// The body of `POST /silences/{id}/extend`.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct ExtendBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extend_secs: Option<u64>,
}

/// The body of a new silence. `nodes` are the ids `--node` resolved to.
pub fn silence_body(f: &CreateFlags, nodes: Vec<String>) -> Result<SilenceBody> {
    let s = &f.scope;
    let scope = if s.workspace_wide {
        Scope::Workspace
    } else if let Some(id) = &s.cluster {
        Scope::Cluster { id: id.clone() }
    } else if let Some(id) = &s.environment {
        Scope::Environment { id: id.clone() }
    } else if !s.nodes.is_empty() {
        Scope::Servers { ids: dedup(nodes) }
    } else if !s.apps.is_empty() {
        Scope::Services { ids: dedup(s.apps.clone()) }
    } else {
        return Err(CliError::usage("pass one scope: --workspace-wide, --cluster, --environment, --node or --service"));
    };

    if let (Some(a), Some(b)) = (f.min_severity, f.max_severity)
        && rank(a) > rank(b)
    {
        return Err(CliError::usage("--min-severity is worse than --max-severity: no alarm would match"));
    }

    let reason = f.reason.trim();
    if reason.is_empty() {
        return Err(CliError::usage("--reason is empty: say why alarms are quiet"));
    }

    Ok(SilenceBody {
        workspace_id: f.workspace.clone(),
        scope,
        rules: dedup(f.rules.clone()),
        min_severity: f.min_severity,
        max_severity: f.max_severity,
        starts_at: f.starts_at.as_deref().map(|t| parse_time("starts-at", t)).transpose()?,
        ends_at: f.end.ends_at.as_deref().map(|t| parse_time("ends-at", t)).transpose()?,
        duration_secs: f.end.duration.as_deref().map(|d| parse_duration("duration", d)).transpose()?,
        reason: reason.to_owned(),
    })
}

/// The body of an extension.
pub fn extend_body(f: &ExtendFlags) -> Result<ExtendBody> {
    Ok(ExtendBody {
        ends_at: f.until.as_deref().map(|t| parse_time("until", t)).transpose()?,
        extend_secs: f.by.as_deref().map(|d| parse_duration("by", d)).transpose()?,
    })
}

const fn rank(s: Severity) -> u8 {
    match s {
        Severity::Info => 0,
        Severity::Warning => 1,
        Severity::Major => 2,
        Severity::Critical => 3,
    }
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(items.len());

    for i in items {
        if !out.contains(&i) {
            out.push(i);
        }
    }

    out
}
