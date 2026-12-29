//! `forge audit`: read and verify the audit log.

use clap::Subcommand;
use serde_json::Value;

use crate::error::{CliError, Exit, Result};
use crate::out::{self};
use crate::{Global, connect, target};

use crate::support::*;

mod export;

#[derive(Subcommand, Debug)]
#[allow(clippy::large_enum_variant, reason = "parsed once per run")]
pub enum AuditCmd {
    /// Recent entries, newest first. Filters run on the server over the
    /// newest 10,000 entries.
    List {
        #[command(flatten)]
        paging: out::Paging,
        /// Only entries older than this sequence number (a cursor: the
        /// `SEQ` of the last row you have).
        #[arg(long)]
        before: Option<i64>,
        /// Only older entries: a duration back from now (`30m`, `12h`, `7d`),
        /// a time such as `2026-11-20T02:00Z`, or epoch milliseconds.
        #[arg(long)]
        until: Option<String>,
        /// Actions starting with this, such as `stack.` or `auth.login`.
        #[arg(long)]
        action: Option<String>,
        /// Actor containing this, such as `user:<id>` or `system:forge`.
        #[arg(long)]
        actor: Option<String>,
        /// success, denied or failure.
        #[arg(long)]
        outcome: Option<String>,
        /// Resource containing this, such as `server:<id>`.
        #[arg(long)]
        resource: Option<String>,
        /// Only newer entries: like `--until`.
        #[arg(long)]
        since: Option<String>,
        /// Only this workspace's entries (id). Needs `audit.read` on that
        /// workspace instead of the platform: for auditors granted there.
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Verify the hash chain and signatures (exit 1 if broken).
    Verify,
    /// Download the matching entries as CSV or NDJSON, newest first (at
    /// most 100,000 rows). The export itself is recorded as `audit.export`.
    Export {
        /// csv or ndjson.
        #[arg(long, value_enum, default_value_t = export::ExportFormat::Csv)]
        format: export::ExportFormat,
        /// The file to write (refuses an existing one); `-` for stdout.
        #[arg(long)]
        out: std::path::PathBuf,
        #[command(flatten)]
        filter: export::ExportFilter,
    },
}

/// `--since`: see [`parse_time_back`].
pub(crate) fn parse_since(s: &str) -> Result<i64> {
    parse_time_back("--since", s)
}

/// A time for the flag `flag`: a duration back from now (`90s`, `30m`, `12h`,
/// `7d`), a date and time with its offset (`2026-11-20T02:00Z`), or epoch
/// milliseconds.
pub(crate) fn parse_time_back(flag: &str, s: &str) -> Result<i64> {
    let s = s.trim();

    if let Some(secs) = duration_secs(s) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());

        return Ok(i64::try_from(now).unwrap_or(i64::MAX).saturating_sub(secs.saturating_mul(1000)));
    }

    super::alerts::silences::parse_time(flag.trim_start_matches('-'), s).map_err(|_| {
        CliError::usage(format!("{flag}: `{s}` is not 30m, 12h, 7d, a time such as 2026-11-20T02:00Z, or epoch ms"))
    })
}

/// The seconds of `90s`, `30m`, `12h` or `7d`.
fn duration_secs(s: &str) -> Option<i64> {
    let (num, unit) = [('s', 1), ('m', 60), ('h', 3600), ('d', 86_400)]
        .into_iter()
        .find_map(|(c, u)| Some((s.strip_suffix(c)?, u)))?;

    num.parse::<u32>().ok().map(|n| i64::from(n) * unit)
}

pub async fn audit(g: &Global, cmd: AuditCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        AuditCmd::List { paging, before, until, action, actor, outcome, resource, since, workspace } => {
            let mut filter = String::new();

            for (k, v) in [
                ("action", action),
                ("actor", actor),
                ("outcome", outcome),
                ("resource", resource),
                ("workspace", workspace),
            ] {
                if let Some(v) = v {
                    filter.push_str(&format!("&{k}={}", enc(&v)));
                }
            }

            if let Some(s) = since {
                filter.push_str(&format!("&since={}", parse_since(&s)?));
            }

            if let Some(u) = until {
                filter.push_str(&format!("&until={}", parse_since(&u)?));
            }

            // Keyset pages of up to 200 entries (`/audit/page`), walked until
            // the requested page is covered; the first page carries the total.
            let page: out::Page = paging.into();
            let want = page.fetch();
            let mut rows: Vec<Value> = Vec::new();
            let mut cursor = before;
            let mut total = None;

            loop {
                let per = want.map_or(200, |w| w.saturating_sub(rows.len()).clamp(1, 200));
                let mut path = format!("/api/v1/audit/page?limit={per}{filter}");

                if total.is_none() {
                    path.push_str("&total=true");
                }

                if let Some(c) = cursor {
                    path.push_str(&format!("&before={c}"));
                }

                let p = api.get(&path).await?;

                if total.is_none() {
                    total = p["total"].as_u64().and_then(|n| usize::try_from(n).ok());
                }

                rows.extend(p["entries"].as_array().cloned().unwrap_or_default());
                cursor = p["next_cursor"].as_i64();

                if cursor.is_none() || want.is_some_and(|w| rows.len() >= w) {
                    break;
                }
            }

            let total = match total {
                Some(n) => out::Total::Known(n),
                None if cursor.is_some() => out::Total::AtLeast,
                None => out::Total::Rows,
            };

            out::list(
                g.output,
                rows,
                Some(&[
                    ("SEQ", "/seq"),
                    ("AT", "/at"),
                    ("ACTOR", "/actor"),
                    ("ACTION", "/action"),
                    ("OUTCOME", "/outcome"),
                    ("RESOURCE", "/resource"),
                ]),
                page,
                total,
            );
            Ok(())
        }
        AuditCmd::Export { format, out, filter } => export::run(g, &mut api, format, &out, filter).await,
        AuditCmd::Verify => {
            let v = api.get("/api/v1/audit/verify").await?;
            show(g, &v, None)?;

            if v["ok"] == true {
                Ok(())
            } else {
                Err(CliError::new(Exit::General, "audit chain verification failed").with_code("audit_broken"))
            }
        }
    }
}

#[cfg(test)]
mod tests;
