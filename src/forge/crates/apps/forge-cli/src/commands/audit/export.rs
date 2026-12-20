//! `forge audit export`: streams `GET /api/v1/audit/export` into a file or
//! stdout.

use std::io::Write as _;
use std::path::Path;

use clap::{Args, ValueEnum};
use serde_json::Value;

use super::{parse_since, parse_time_back};
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::support::enc;
use crate::{Global, out};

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
    /// Only newer entries: a duration (`30m`, `12h`, `7d`) or epoch milliseconds.
    #[arg(long)]
    pub since: Option<String>,
    /// Only older entries: a duration back from now or epoch milliseconds.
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

/// Downloads the export to `dest` (`-`: stdout). A file is written through
/// a `.forge-part` file and renamed when complete, so a cut-short export
/// never looks finished.
pub(super) async fn run(
    g: &Global,
    api: &mut Api,
    format: ExportFormat,
    dest: &Path,
    filter: ExportFilter,
) -> Result<()> {
    let path = export_path(format, filter)?;
    let to_stdout = dest.as_os_str() == "-";

    if !to_stdout && dest.exists() {
        return Err(CliError::new(Exit::Conflict, format!("{} exists; refusing to overwrite", dest.display())));
    }

    let mut resp = api.send(reqwest::Method::GET, &path, None).await?;

    if to_stdout {
        let mut stdout = std::io::stdout().lock();

        while let Some(chunk) = resp.chunk().await.map_err(|e| CliError::new(Exit::Transport, e.to_string()))? {
            stdout.write_all(&chunk)?;
        }

        stdout.flush()?;

        return Ok(());
    }

    let tmp = dest.with_extension("forge-part");

    // Audit records name people and addresses: owner-only, like credentials.
    let mut file = crate::ctx::create_private(&tmp)?;
    let mut bytes = 0u64;
    let mut lines = 0u64;

    let res: Result<()> = async {
        while let Some(chunk) = resp.chunk().await.map_err(|e| CliError::new(Exit::Transport, e.to_string()))? {
            file.write_all(&chunk)?;
            bytes += chunk.len() as u64;
            lines += chunk.iter().filter(|b| **b == b'\n').count() as u64;
        }

        file.sync_all()?;
        Ok(())
    }
    .await;
    drop(file);

    if let Err(e) = res {
        // Best effort: the error that stopped the export is what matters.
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    std::fs::rename(&tmp, dest)?;

    // A CSV file starts with its header line.
    let rows = if format == ExportFormat::Csv { lines.saturating_sub(1) } else { lines };
    let summary = serde_json::Map::from_iter([
        ("file".to_owned(), Value::from(dest.display().to_string())),
        ("format".to_owned(), Value::from(format.as_str())),
        ("rows".to_owned(), Value::from(rows)),
        ("bytes".to_owned(), Value::from(bytes)),
    ]);
    out::result(g.output, &Value::Object(summary), None);

    Ok(())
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
