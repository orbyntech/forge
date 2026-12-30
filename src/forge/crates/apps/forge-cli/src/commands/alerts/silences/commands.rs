//! The `forge alerts silences` subcommands and their flags.

use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};

use crate::commands::alerts::notify::Severity;
use crate::out;

/// Where a silence stands, by the server's clock.
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// It starts later (a maintenance window that has not begun).
    Scheduled,
    /// It holds notifications back now.
    Active,
    /// Its end has passed, or it was ended early.
    Expired,
}

impl State {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Active => "active",
            Self::Expired => "expired",
        }
    }
}

/// What a new silence covers: exactly one kind.
#[derive(Args, Debug, Default, Clone)]
#[group(id = "scope", required = true, multiple = false)]
pub struct ScopeFlags {
    /// Every alarm of the workspace.
    #[arg(long)]
    pub workspace_wide: bool,
    /// Alarms on this cluster's nodes and the services on them (cluster id).
    #[arg(long, value_name = "CLUSTER")]
    pub cluster: Option<String>,
    /// Alarms on this environment's services and nodes (environment id).
    #[arg(long, value_name = "ENVIRONMENT")]
    pub environment: Option<String>,
    /// Alarms on this node itself and its packages, not on the services that
    /// run there (id, host name or name); repeat for up to 100.
    #[arg(long = "node", value_name = "NODE")]
    pub nodes: Vec<String>,
    /// Alarms on this service (id); repeat for up to 100.
    #[arg(long = "service", value_name = "SERVICE")]
    pub apps: Vec<String>,
}

/// When a new silence ends: exactly one of the two.
#[derive(Args, Debug, Default, Clone)]
#[group(id = "end", required = true, multiple = false)]
pub struct EndFlags {
    /// Length from the start: 1m to 30d (`30m`, `2h`, `1d`, `1h30m`).
    #[arg(long, value_name = "DURATION")]
    pub duration: Option<String>,
    /// End time: RFC 3339 (`2026-11-20T06:00:00Z`) or epoch milliseconds.
    #[arg(long, value_name = "TIME")]
    pub ends_at: Option<String>,
}

#[derive(Args, Debug, Clone)]
pub struct CreateFlags {
    #[command(flatten)]
    pub scope: ScopeFlags,
    /// Only alarms of this rule (rule id); repeat for up to 100. Default: every rule.
    #[arg(long = "rule", value_name = "RULE")]
    pub rules: Vec<String>,
    /// Only alarms of this severity and worse. Default: no lower bound.
    #[arg(long, value_enum, value_name = "SEVERITY")]
    pub min_severity: Option<Severity>,
    /// Only alarms of this severity and milder; a worse alarm still
    /// notifies. Default: no upper bound.
    #[arg(long, value_enum, value_name = "SEVERITY")]
    pub max_severity: Option<Severity>,
    /// Start: RFC 3339 (`2026-11-20T02:00:00Z`) or epoch milliseconds, up to
    /// 365 days ahead. Default: now. A later start makes a maintenance window.
    #[arg(long, value_name = "TIME")]
    pub starts_at: Option<String>,
    #[command(flatten)]
    pub end: EndFlags,
    /// Why alarms are quiet, 1 to 500 characters (required).
    #[arg(long)]
    pub reason: String,
    /// The workspace (id). Default: this deployment's workspace.
    #[arg(long)]
    pub workspace: Option<String>,
}

/// How far to move a silence's end: exactly one of the two.
#[derive(Args, Debug, Default, Clone)]
#[group(id = "extend", required = true, multiple = false)]
pub struct ExtendFlags {
    /// Time to add to the current end (`30m`, `2h`, `1d`).
    #[arg(long, value_name = "DURATION")]
    pub by: Option<String>,
    /// The new end, later than the current one: RFC 3339 or epoch milliseconds.
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum SilencesCmd {
    /// Silences and maintenance windows, latest start first.
    List {
        /// Only silences in this state.
        #[arg(long, value_enum)]
        state: Option<State>,
        /// Only this workspace's silences (id).
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One silence.
    #[command(alias = "get")]
    Show {
        /// The silence (id).
        id: String,
    },
    /// Create a silence, or a maintenance window with a later --starts-at.
    Create {
        #[command(flatten)]
        flags: CreateFlags,
    },
    /// Move a silence's end later.
    Extend {
        /// The silence (id).
        id: String,
        #[command(flatten)]
        flags: ExtendFlags,
    },
    /// End a silence now; alarms it covered that still fire notify again.
    End {
        /// The silence (id).
        id: String,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
}
