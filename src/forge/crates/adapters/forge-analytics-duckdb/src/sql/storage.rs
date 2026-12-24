//! What the day files hold: sizes, row counts and columns.

use std::collections::HashMap;
use std::sync::Arc;

use duckdb::Connection;
use forge_core::analytics_sql::{ServiceLogs, SqlColumn, StorageGroup, StorageKind, StorageStats, StorageTable};

use super::TABLES;
use crate::Error;
use crate::catalog::Catalog;
use crate::parts::{Family, Part};

const fn kind(f: Family) -> StorageKind {
    match f {
        Family::Logs => StorageKind::Logs,
        Family::Metrics => StorageKind::Metrics,
        Family::Processes => StorageKind::Processes,
        Family::Rollups => StorageKind::Rollups,
    }
}

/// Size of a day file with its write-ahead log. A file that expired
/// meanwhile counts as nothing.
fn size(catalog: &Catalog, p: Part) -> u64 {
    let path = p.path(catalog.root());

    [path.with_extension("duckdb.wal"), path].iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum()
}

fn columns(c: &Connection, p: Part, table: &str) -> Result<Vec<SqlColumn>, Error> {
    let mut st = c.prepare(
        "SELECT column_name, data_type FROM duckdb_columns() WHERE database_name = ? AND table_name = ? \
         ORDER BY column_index",
    )?;
    let rows = st.query_map([p.alias().as_str(), table], |r| Ok(SqlColumn { name: r.get(0)?, kind: r.get(1)? }))?;

    Ok(rows.collect::<Result<_, _>>()?)
}

/// Reads every table's figures, one file at a time.
pub fn stats(catalog: &Arc<Catalog>, c: &Connection) -> Result<StorageStats, Error> {
    let mut groups = Vec::with_capacity(Family::ALL.len());

    for family in Family::ALL {
        let mut tables: Vec<(&str, StorageTable)> = TABLES
            .iter()
            .filter(|t| t.family == family)
            .map(|t| {
                let name = t.name.to_owned();

                (t.time, StorageTable { name, rows: 0, bytes: None, oldest: None, newest: None, columns: Vec::new() })
            })
            .collect();
        let (mut bytes, mut files) = (0, 0);

        for part in catalog.files(family) {
            let lease = catalog.lease(&[part], false)?;
            if lease.parts().is_empty() {
                continue;
            }

            bytes += size(catalog, part);
            files += 1;

            for (time, t) in &mut tables {
                if t.columns.is_empty() {
                    t.columns = columns(c, part, &t.name)?;
                }

                let sql = format!("SELECT count(*), min({time}), max({time}) FROM {}.{}", part.alias(), t.name);
                let (n, lo, hi): (u64, Option<i64>, Option<i64>) =
                    c.query_row(&sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                t.rows += n;
                t.oldest = t.oldest.into_iter().chain(lo).min();
                t.newest = t.newest.max(hi);
            }
        }

        groups.push(StorageGroup {
            kind: kind(family),
            bytes,
            files,
            tables: tables.into_iter().map(|(_, t)| t).collect(),
        });
    }

    Ok(StorageStats { engine: "duckdb".into(), groups })
}

/// The log events per service, one file at a time.
pub fn log_services(catalog: &Arc<Catalog>, c: &Connection) -> Result<Vec<ServiceLogs>, Error> {
    let mut all: HashMap<Option<String>, ServiceLogs> = HashMap::new();

    for part in catalog.files(Family::Logs) {
        let lease = catalog.lease(&[part], false)?;
        if lease.parts().is_empty() {
            continue;
        }

        let text = ["message", "message_template", "exception", "properties"]
            .map(|col| format!("coalesce(strlen({col}), 0)"))
            .join(" + ");
        let sql = format!(
            "SELECT service_id, count(*), CAST(sum({text}) AS UBIGINT), min(ts), max(ts) FROM {}.app_logs GROUP BY 1",
            part.alias()
        );
        let mut st = c.prepare(&sql)?;
        let rows = st.query_map([], |r| {
            Ok(ServiceLogs {
                service_id: r.get(0)?,
                rows: r.get(1)?,
                text_bytes: r.get(2)?,
                oldest: r.get(3)?,
                newest: r.get(4)?,
            })
        })?;

        for row in rows {
            let row = row?;

            all.entry(row.service_id.clone())
                .and_modify(|s| {
                    s.rows += row.rows;
                    s.text_bytes += row.text_bytes;
                    s.oldest = s.oldest.min(row.oldest);
                    s.newest = s.newest.max(row.newest);
                })
                .or_insert(row);
        }
    }

    Ok(all.into_values().collect())
}
