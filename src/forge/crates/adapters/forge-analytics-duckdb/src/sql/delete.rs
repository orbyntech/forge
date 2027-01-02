//! Deleting an administrator's selection, on the writer thread.
//!
//! One transaction writes one file, so a delete commits file by file. When
//! it stops half-way, the files already done stay deleted and the error says
//! how many rows that was; running it again deletes the rest.

use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};

use duckdb::{Connection, params};

use super::{Table, sql_error};
use crate::Error;
use crate::jobs;
use crate::parts::{Family, Part};
use crate::writer::Writer;

/// Deletes the rows of `t` that match `filter` (every row without one).
/// `filter` has passed `check::condition`; `stop` is set at the time limit.
pub fn rows(w: &mut Writer, c: &Connection, t: Table, filter: Option<&str>, stop: &AtomicBool) -> Result<u64, Error> {
    let filter = filter.unwrap_or("TRUE");

    // The hourly history keeps what the minutes added up to. It also means
    // the whole file is folded, which `minutes` relies on.
    if t.family == Family::Metrics {
        jobs::rollups(w)?;
    }

    let mut deleted = 0u64;

    for part in w.catalog.files(t.family) {
        let one = if stop.load(Ordering::SeqCst) { Err(Error::Timeout) } else { from_file(w, c, t, part, filter) };

        match one {
            Ok(n) => deleted += n,
            Err(e) => {
                let why = if stop.load(Ordering::SeqCst) { "it reached its time limit".into() } else { e.to_string() };

                return Err(Error::Invalid(format!(
                    "the delete stopped after {deleted} rows: {why}; run it again to delete the rest"
                )));
            }
        }
    }

    Ok(deleted)
}

fn from_file(w: &mut Writer, c: &Connection, t: Table, part: Part, filter: &str) -> Result<u64, Error> {
    let lease = w.catalog.lease(&[part], false)?;
    if lease.parts().is_empty() {
        return Ok(0);
    }

    // Only today's file still gets rows.
    let n = if t.family == Family::Metrics && part.index >= w.today() {
        minutes(w, c, t, part, filter)?
    } else {
        let sql = format!("DELETE FROM {}.{} WHERE (\n{filter}\n)", part.alias(), t.name);

        c.execute(&sql, []).map_err(|e| sql_error(&e))? as u64
    };

    // Gives the space back; it needs no other writer, so it may wait for the
    // hourly compaction.
    if n > 0
        && let Err(e) = w.catalog.checkpoint(part)
    {
        tracing::debug!(file = %part.file_name(), error = %e, "the space of deleted rows is freed later");
    }

    Ok(n)
}

/// Deletes from today's minute table. `meta.rolled` counts the folded rows
/// by row id, and a delete leaves gaps in those, so the rows that stay move
/// to a new table with ids from zero.
fn minutes(w: &mut Writer, c: &Connection, t: Table, part: Part, filter: &str) -> Result<u64, Error> {
    let at = format!("{}.{}", part.alias(), t.name);
    let keep = format!("(\n{filter}\n) IS NOT TRUE");
    let of = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).map_err(|e| sql_error(&e));
    let (all, stay) =
        (of(&format!("SELECT count(*) FROM {at}"))?, of(&format!("SELECT count(*) FROM {at} WHERE {keep}"))?);

    if all == stay {
        return Ok(0);
    }

    // Readers combine the rollups with newer minutes under this lock.
    let mut rolled = w.rolled.write().unwrap_or_else(PoisonError::into_inner);

    // The bound first: a crash in between folds some minutes twice, which
    // changes no average or maximum (see `schema`). The other way round,
    // new minutes would never be folded.
    w.conn.execute("DELETE FROM meta.rolled WHERE part = ? AND tbl = ?", params![part.index, t.name])?;
    w.conn.execute("INSERT INTO meta.rolled VALUES (?, ?, ?)", params![part.index, t.name, stay])?;
    rolled.insert((part.index, t.name), stay);

    let done = c.execute_batch(&format!(
        "BEGIN;
         CREATE TABLE {at}_kept AS SELECT * FROM {at} WHERE {keep};
         DROP TABLE {at};
         ALTER TABLE {at}_kept RENAME TO {};
         COMMIT",
        t.name
    ));

    if let Err(e) = done {
        let _ = c.execute_batch("ROLLBACK");
        return Err(sql_error(&e));
    }

    Ok(u64::try_from(all - stay).unwrap_or(0))
}
