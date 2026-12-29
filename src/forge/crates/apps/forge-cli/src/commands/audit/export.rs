//! `forge audit export`: streams `GET /api/v1/audit/export` into a file or
//! stdout.

use std::path::Path;

use clap::{Args, ValueEnum};

use super::{parse_since, parse_time_back};
use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::support::{enc, save_export};

/// The file format of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ExportFormat {
    Csv,
    Ndjson,
}

impl ExportFormat {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Ndjson => "ndjson",
        }
    }
}

/// The filters of `forge audit export`, the same as `forge audit list`'s.
#[derive(Args, Debug, Clone, Default)]
pub struct ExportFilter {
    /// Actions starting with this, such as `stack.` or `auth.login`.
    #[arg(long)]
    pub action: Option<String>,
    /// Actor containing this, such as `user:<id>` or `system:forge`.
    #[arg(long)]
    pub actor: Option<String>,
    /// success, denied or failure.
    #[arg(long)]
    pub outcome: Option<String>,
    /// Resource containing this, such as `server:<id>`.
    #[arg(long)]
    pub resource: Option<String>,
    /// Only newer entries: a duration (`30m`, `12h`, `7d`), a time such as
    /// `2026-11-20T02:00Z`, or epoch milliseconds.
    #[arg(long)]
    pub since: Option<String>,
    /// Only older entries: like `--since`.
    #[arg(long)]
    pub until: Option<String>,
    /// Only this workspace's entries (id). Needs `audit.read` on that
    /// workspace instead of the platform.
    #[arg(long)]
    pub workspace: Option<String>,
}

/// The export's path and query string.
pub(super) fn export_path(format: ExportFormat, f: ExportFilter) -> Result<String> {
    let mut path = format!("/api/v1/audit/export?format={}", format.as_str());

    for (k, v) in [
        ("action", f.action),
        ("actor", f.actor),
        ("outcome", f.outcome),
        ("resource", f.resource),
        ("workspace", f.workspace),
    ] {
        if let Some(v) = v {
            path.push_str(&format!("&{k}={}", enc(&v)));
        }
    }

    if let Some(s) = f.since {
        path.push_str(&format!("&since={}", parse_since(&s)?));
    }

    if let Some(u) = f.until {
        path.push_str(&format!("&until={}", parse_time_back("--until", &u)?));
    }

    Ok(path)
}

/// Downloads the export to `dest` (`-`: stdout).
pub(super) async fn run(
    g: &Global,
    api: &mut Api,
    format: ExportFormat,
    dest: &Path,
    filter: ExportFilter,
) -> Result<()> {
    save_export(g, api, &export_path(format, filter)?, format.as_str(), dest).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_carries_the_format_and_the_filters_given() {
        assert_eq!(export_path(ExportFormat::Csv, ExportFilter::default()).unwrap(), "/api/v1/audit/export?format=csv");

        let f = ExportFilter {
            action: Some("auth.".into()),
            outcome: Some("denied".into()),
            since: Some("1000".into()),
            until: Some("2000".into()),
            ..ExportFilter::default()
        };
        assert_eq!(
            export_path(ExportFormat::Ndjson, f).unwrap(),
            "/api/v1/audit/export?format=ndjson&action=auth.&outcome=denied&since=1000&until=2000"
        );
        assert!(
            export_path(ExportFormat::Csv, ExportFilter { since: Some("soon".into()), ..ExportFilter::default() })
                .is_err()
        );
    }
}
