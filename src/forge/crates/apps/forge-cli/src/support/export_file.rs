//! Writing an export the server streams to a file or stdout.

use std::io::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::{Global, out};

/// Downloads `path` (CSV or JSON lines, as `format` says) to `dest` (`-`:
/// stdout). A file is written through a `.forge-part` file and renamed when
/// complete, so a cut-short export never looks finished. It is readable by
/// its owner only: exports name people, addresses and customers.
pub async fn save_export(g: &Global, api: &mut Api, path: &str, format: &str, dest: &Path) -> Result<()> {
    let to_stdout = dest.as_os_str() == "-";

    if !to_stdout && dest.exists() {
        return Err(CliError::new(Exit::Conflict, format!("{} exists; refusing to overwrite", dest.display())));
    }

    let mut resp = api.send(reqwest::Method::GET, path, None).await?;

    if to_stdout {
        let mut stdout = std::io::stdout().lock();
        let mut start = true;

        while let Some(chunk) = resp.chunk().await.map_err(|e| CliError::new(Exit::Transport, e.to_string()))? {
            stdout.write_all(if start { without_mark(&chunk) } else { &chunk })?;
            start = false;
        }

        stdout.flush()?;

        return Ok(());
    }

    let tmp = dest.with_extension("forge-part");
    let mut file = crate::ctx::create_private(&tmp)?;
    let mut bytes = 0u64;
    let mut rows = RowCount::new(format == "csv");

    let res: Result<()> = async {
        while let Some(chunk) = resp.chunk().await.map_err(|e| CliError::new(Exit::Transport, e.to_string()))? {
            file.write_all(&chunk)?;
            bytes += chunk.len() as u64;
            rows.read(&chunk);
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

    let summary = serde_json::Map::from_iter([
        ("file".to_owned(), Value::from(dest.display().to_string())),
        ("format".to_owned(), Value::from(format)),
        ("rows".to_owned(), Value::from(rows.rows())),
        ("bytes".to_owned(), Value::from(bytes)),
    ]);
    out::result(g.output, &Value::Object(summary), None);

    Ok(())
}

/// The start of an export without the byte order mark that a CSV has for
/// Excel: the next program in a pipe would read it as part of the first name.
fn without_mark(chunk: &[u8]) -> &[u8] {
    chunk.strip_prefix("\u{feff}".as_bytes()).unwrap_or(chunk)
}

/// Counts the records of a file; a line break inside a quoted CSV field,
/// such as a stack trace, does not end one.
struct RowCount {
    csv: bool,
    quoted: bool,
    ends: u64,
}

impl RowCount {
    const fn new(csv: bool) -> Self {
        Self { csv, quoted: false, ends: 0 }
    }

    fn read(&mut self, chunk: &[u8]) {
        for b in chunk {
            match b {
                b'"' if self.csv => self.quoted = !self.quoted,
                b'\n' if !self.quoted => self.ends += 1,
                _ => {}
            }
        }
    }

    /// The records, without the header line of a CSV file.
    const fn rows(&self) -> u64 {
        self.ends.saturating_sub(self.csv as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_gets_no_byte_order_mark() {
        assert_eq!(without_mark("\u{feff}time".as_bytes()), b"time");
        assert_eq!(without_mark(b"{}"), b"{}");
    }

    #[test]
    fn a_record_may_span_lines() {
        let mut csv = RowCount::new(true);
        csv.read(b"time,message\n1,\"one\ntwo \"\"thr");
        csv.read(b"ee\"\"\n\"\n2,x\n");
        assert_eq!(csv.rows(), 2);

        let mut json = RowCount::new(false);
        json.read(b"{\"a\":\"\\\"\"}\n{}\n");
        assert_eq!(json.rows(), 2);
    }
}
