//! Log exports (D-297): DuckDB's own `COPY` writes a file under the store,
//! and the reader follows the file while it grows, so the first bytes leave
//! at once and no row is held here.
//!
//! Text is written in slices of event time, each small enough to be sorted in
//! memory, so neither the memory nor the disk an export needs grows with the
//! store. Parquet is one file, in row groups of about the same size.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use duckdb::InterruptHandle;
use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{EXPORT_CHUNK_BYTES, ExportChunks, ExportFormat, ExportScope, LogExport};
use tokio::io::AsyncReadExt;
use tokio::task::JoinHandle;

use super::refused;
use crate::Error;
use crate::catalog::{Catalog, Lease, quote};
use crate::parts::{Family, Part};
use crate::store::free_disk_bytes;

/// Pause before looking for new bytes again.
const POLL: Duration = Duration::from_millis(15);

/// Rows DuckDB collects before it writes them: half of its default, which
/// also halves the memory a thread holds. DuckDB calls it a row group for
/// text files too.
const BATCH_ROWS: u32 = 61_440;

/// The same limit in bytes, for long messages: DuckDB holds a batch in memory
/// a few times over, and a store may have as little as 256 MB.
const BATCH_BYTES: u32 = 8 * 1024 * 1024;

/// The text sorted at once. DuckDB needs a few times as much memory for it.
const SLICE_BYTES: u64 = 16 * 1024 * 1024;

/// The event time as `2026-11-22T10:00:00.123Z`.
const TIME: &str = "strftime(epoch_ms(ts), '%Y-%m-%dT%H:%M:%S.%gZ')";

/// A value as one TSV field.
fn field(col: &str) -> String {
    format!(
        "replace(replace(replace(replace(coalesce({col}, ''), '\\', '\\\\'), chr(9), '\\t'), chr(10), '\\n'), \
         chr(13), '\\r')"
    )
}

/// The `SELECT` list for `q`.
fn columns(q: &LogExport) -> String {
    let stored = forge_core::analytics_sql::EXPORT_COLUMNS.iter().skip(1);

    match q.format {
        ExportFormat::Txt => {
            // The service is named by the file when it holds only one.
            let origin = match q.scope {
                ExportScope::Service(_) => "container_name",
                _ => "coalesce(nullif(container_name, ''), service_id, source)",
            };

            format!(
                "concat({TIME}, ' ', level, ' ', nullif({origin}, '') || ' ', message, \
                 chr(10) || nullif(exception, '')) AS line"
            )
        }
        ExportFormat::Tsv => {
            let rest: Vec<String> = stored.map(|c| format!("{} AS {c}", field(c))).collect();
            format!("{TIME} AS time, {}", rest.join(", "))
        }
        ExportFormat::Parquet => {
            let rest: Vec<&str> = stored.copied().collect();
            format!("epoch_ms(ts) AS time, {}", rest.join(", "))
        }
    }
}

/// Bytes of a stored row that end up in the export.
fn row_bytes(format: ExportFormat) -> String {
    let columns: &[&str] = match format {
        ExportFormat::Txt => &["message", "exception"],
        ExportFormat::Tsv | ExportFormat::Parquet => &["message", "exception", "message_template", "properties"],
    };

    let long: Vec<String> = columns.iter().map(|c| format!("coalesce(strlen({c}), 0)")).collect();

    // The other columns are short.
    format!("200 + {}", long.join(" + "))
}

/// The seconds at which the slices of `part` start, in order, and whether
/// each is small enough to sort.
fn slices_sql(q: &LogExport, part: &Part) -> String {
    format!(
        "SELECT min(s), sum(b) <= {max} FROM (
           SELECT s, b, (sum(b) OVER (ORDER BY s ROWS UNBOUNDED PRECEDING) - 1) // {SLICE_BYTES} AS slice FROM (
             SELECT ts // 1000 AS s, sum({bytes})::BIGINT AS b FROM {db}.app_logs WHERE {filter} GROUP BY 1))
         GROUP BY slice ORDER BY 1",
        max = 2 * SLICE_BYTES,
        bytes = row_bytes(q.format),
        db = part.alias(),
        filter = q.scope.condition("service_id"),
    )
}

/// What is left of an export.
#[derive(Debug)]
enum Step {
    /// A day file still to be cut into slices.
    Day(Part),
    Copy(Rows),
}

/// What one `COPY` writes.
#[derive(Debug)]
enum Rows {
    /// One slice of a day file as text.
    Slice(Slice),
    /// Everything, for a format that is one file.
    Whole(Vec<Part>),
}

/// Rows of `part` from the second `from` up to the second `to`.
#[derive(Debug, Clone)]
struct Slice {
    part: Part,
    from: Option<i64>,
    to: Option<i64>,
    /// `false` for a second that alone is too much to sort: its rows are
    /// written about as they arrived.
    sort: bool,
}

/// Cuts a day file into slices. The outer ones are open, so no row is left out.
fn slices(conn: &duckdb::Connection, q: &LogExport, part: Part) -> Result<Vec<Rows>, Error> {
    let mut stmt = conn.prepare(&slices_sql(q, &part))?;
    let starts = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)))?
        .collect::<Result<Vec<_>, duckdb::Error>>()?;

    if starts.is_empty() {
        // Still a step: it writes the header of an export without rows.
        return Ok(vec![Rows::Slice(Slice { part, from: None, to: None, sort: true })]);
    }

    Ok(starts
        .iter()
        .enumerate()
        .map(|(i, (start, sort))| {
            Rows::Slice(Slice {
                part,
                from: (i > 0).then_some(*start),
                to: starts.get(i + 1).map(|(next, _)| *next),
                sort: *sort,
            })
        })
        .collect())
}

/// The `COPY` of `rows` into `file`.
fn copy(rows: &str, options: &str, file: &str) -> String {
    format!(
        "COPY ({rows}) TO {} ({options}, ROW_GROUP_SIZE {BATCH_ROWS}, \
         ROW_GROUP_SIZE_BYTES {BATCH_BYTES}, USE_TMP_FILE false)",
        quote(file)
    )
}

/// The `COPY` of one slice; `first` writes the header of a TSV.
fn copy_slice(q: &LogExport, slice: &Slice, file: &str, first: bool) -> String {
    let mut rows =
        format!("SELECT {} FROM {}.app_logs WHERE {}", columns(q), slice.part.alias(), q.scope.condition("service_id"));

    if let Some(from) = slice.from {
        rows.push_str(&format!(" AND ts >= {}", from * 1000));
    }

    if let Some(to) = slice.to {
        rows.push_str(&format!(" AND ts < {}", to * 1000));
    }

    if slice.sort {
        rows.push_str(" ORDER BY ts");
    }

    let (header, delimiter) = match q.format {
        ExportFormat::Tsv => (first, "\t"),
        _ => (false, ""),
    };

    // Without quotes and escapes a value is written as it is.
    let options = format!(
        "FORMAT csv, HEADER {header}, QUOTE '', ESCAPE '', DELIMITER '{delimiter}', PRESERVE_ORDER {}",
        slice.sort
    );

    copy(&rows, &options, file)
}

/// The `COPY` of `parts` into one Parquet file. Keeping the rows in their
/// stored order would hold many row groups in memory at once.
fn copy_whole(q: &LogExport, parts: &[Part], file: &str) -> String {
    let (columns, filter) = (columns(q), q.scope.condition("service_id"));
    let rows: Vec<String> =
        parts.iter().map(|p| format!("SELECT {columns} FROM {}.app_logs WHERE {filter}", p.alias())).collect();

    copy(&rows.join(" UNION ALL "), "FORMAT parquet, COMPRESSION zstd, PRESERVE_ORDER false", file)
}

/// A file of an export, deleted with the last handle on it.
#[derive(Debug)]
struct ExportFile(PathBuf);

impl ExportFile {
    fn create(catalog: &Catalog) -> std::io::Result<Self> {
        let path = catalog.exports().join(format!("{}.part", uuid::Uuid::new_v4()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);

        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

        options.open(&path)?;

        Ok(Self(path))
    }
}

impl Drop for ExportFile {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_file(&self.0) {
            tracing::warn!(error = %e, "deleting a finished log export failed");
        }
    }
}

/// One `COPY` under way.
struct Running {
    /// Before `_file`: Windows deletes only a file that is not open.
    reader: tokio::fs::File,
    _file: Arc<ExportFile>,
    copy: JoinHandle<Result<(), Error>>,
    stop: Arc<InterruptHandle>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // The thread then ends, and lets go of the file and the day files.
        if !self.copy.is_finished() {
            self.stop.interrupt();
        }
    }
}

/// An export of the day files.
pub(super) struct Export {
    catalog: Arc<Catalog>,
    q: LogExport,
    /// Holds every day file, so none expires halfway.
    lease: Arc<Lease>,
    /// What is still to be written.
    steps: VecDeque<Step>,
    first: bool,
    running: Option<Running>,
}

impl std::fmt::Debug for Export {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Export").field("q", &self.q).field("steps", &self.steps.len()).finish_non_exhaustive()
    }
}

impl Export {
    pub(super) async fn new(catalog: &Arc<Catalog>, q: LogExport, now: i64) -> Result<Self, Error> {
        let files = catalog.clone();
        let lease = tokio::task::spawn_blocking(move || {
            let lease = files.lease(&files.files(Family::Logs), false)?;

            // An empty store still gives a valid file, from today's empty one.
            if lease.parts().is_empty() { files.lease(&[Part::at(Family::Logs, now)], true) } else { Ok(lease) }
        })
        .await
        .map_err(|e| Error::Write(e.to_string()))??;
        let mut parts = lease.parts().to_vec();
        parts.sort_unstable();

        let steps = match q.format {
            ExportFormat::Parquet => VecDeque::from([Step::Copy(Rows::Whole(parts))]),
            ExportFormat::Txt | ExportFormat::Tsv => parts.into_iter().map(Step::Day).collect(),
        };

        Ok(Self { catalog: catalog.clone(), q, lease: Arc::new(lease), steps, first: true, running: None })
    }

    /// The next `COPY`. A day file is cut into slices when its turn comes.
    async fn next_rows(&mut self) -> Result<Option<Rows>, Error> {
        while let Some(step) = self.steps.pop_front() {
            let part = match step {
                Step::Copy(rows) => return Ok(Some(rows)),
                Step::Day(part) => part,
            };

            let (catalog, q, lease) = (self.catalog.clone(), self.q.clone(), self.lease.clone());
            let cut = tokio::task::spawn_blocking(move || {
                let cut = slices(&catalog.connect()?, &q, part);

                // Held until the file is no longer read.
                drop(lease);

                cut
            })
            .await
            .map_err(|e| Error::Write(e.to_string()))??;

            for s in cut.into_iter().rev() {
                self.steps.push_front(Step::Copy(s));
            }
        }

        Ok(None)
    }

    /// Starts the `COPY` of `rows`.
    async fn start(&mut self, rows: Rows) -> Result<Running, Error> {
        let (catalog, q, lease) = (self.catalog.clone(), self.q.clone(), self.lease.clone());
        let first = std::mem::take(&mut self.first);
        let (conn, file) = tokio::task::spawn_blocking(move || {
            Ok::<_, Error>((catalog.connect()?, Arc::new(ExportFile::create(&catalog)?)))
        })
        .await
        .map_err(|e| Error::Write(e.to_string()))??;
        let reader = tokio::fs::File::open(&file.0).await?;
        let stop = conn.interrupt_handle();
        let target = file.clone();
        let copy = tokio::task::spawn_blocking(move || {
            let file = target.0.to_string_lossy();

            let sql = match &rows {
                Rows::Slice(s) => copy_slice(&q, s, &file, first),
                Rows::Whole(parts) => copy_whole(&q, parts, &file),
            };

            let done = conn.execute_batch(&sql);

            // Held until the engine is done with the files, also when the
            // export was dropped meanwhile.
            drop((conn, lease, target));

            Ok(done?)
        });

        Ok(Running { reader, _file: file, copy, stop })
    }

    fn disk_left(&self) -> Result<(), Error> {
        match free_disk_bytes(self.catalog.root()) {
            Some(free) if free < self.q.min_free_bytes => Err(Error::DiskLow),
            _ => Ok(()),
        }
    }

    async fn next(&mut self) -> Result<Option<Vec<u8>>, Error> {
        loop {
            let Some(run) = &mut self.running else {
                let Some(rows) = self.next_rows().await? else { return Ok(None) };
                self.disk_left()?;
                self.running = Some(self.start(rows).await?);

                continue;
            };

            // Asked before reading: a finished copy has written every byte.
            let finished = run.copy.is_finished();
            let mut chunk = Vec::with_capacity(EXPORT_CHUNK_BYTES);
            (&mut run.reader).take(EXPORT_CHUNK_BYTES as u64).read_to_end(&mut chunk).await?;

            if !chunk.is_empty() {
                return Ok(Some(chunk));
            }

            if finished {
                (&mut run.copy).await.map_err(|e| Error::Write(e.to_string()))??;
                self.running = None;

                continue;
            }

            self.disk_left()?;
            tokio::time::sleep(POLL).await;
        }
    }
}

#[async_trait]
impl ExportChunks for Export {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, AnalyticsError> {
        let r = self.next().await;

        // Nothing follows an error.
        if r.is_err() {
            self.running = None;
            self.steps.clear();
        }

        r.map_err(|e| match e {
            Error::DiskLow => AnalyticsError::DiskLow,
            e => refused(e),
        })
    }
}
