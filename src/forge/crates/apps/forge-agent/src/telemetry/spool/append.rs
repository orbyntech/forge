//! Appending rows and sealing the buffer into ready files.

use std::fs::{self, File};
use std::io::{self, Write};

use forge_core::spool::{AppLog, BodyFormat, FileHeader, FileName, Row, VERSION};

use super::*;

impl Spool {
    /// Appends one row; seals first when the buffer is full.
    pub fn append(&self, row: &Row, now_ms: i64) -> Result<(), SpoolError> {
        let line = serde_json::to_vec(row).map_err(|e| SpoolError::Io(e.to_string()))?;
        self.append_line(&line, row.kind(), now_ms)
    }

    /// Appends an application's request body as one `log` row without
    /// parsing it. `key_hash` is the hex SHA-256 of its key.
    pub fn append_app_log(&self, key_hash: &str, body: &str, now_ms: i64) -> Result<(), SpoolError> {
        self.append_app_log_as(key_hash, BodyFormat::Raw, body, now_ms)
    }

    /// Appends one request body of format `fmt` (Seq, OTLP JSON or NDJSON).
    pub fn append_app_log_as(
        &self,
        key_hash: &str,
        fmt: BodyFormat,
        body: &str,
        now_ms: i64,
    ) -> Result<(), SpoolError> {
        // Built without a copy of the body into an owned row.
        #[derive(serde::Serialize)]
        struct Ref<'a> {
            k: &'static str,
            key: &'a str,
            ts: i64,
            fmt: BodyFormat,
            body: &'a str,
        }
        let r = Ref { k: "log", key: key_hash, ts: now_ms, fmt, body };
        let line = serde_json::to_vec(&r).map_err(|e| SpoolError::Io(e.to_string()))?;

        self.append_line(&line, forge_core::spool::Kind::Log, now_ms)
    }

    fn append_line(&self, line: &[u8], kind: forge_core::spool::Kind, now_ms: i64) -> Result<(), SpoolError> {
        let mut inner = self.lock();
        if !inner.buf.is_empty() && (inner.buf.len() + line.len()) as u64 > inner.limits.seal_bytes {
            self.seal_locked(&mut inner, now_ms)?;
        }

        inner.buf.extend_from_slice(line);
        inner.buf.push(b'\n');
        inner.counts.add(kind);
        inner.opened_ms.get_or_insert(now_ms);

        if inner.buf.len() as u64 >= inner.limits.seal_bytes {
            self.seal_locked(&mut inner, now_ms)?;
        }

        Ok(())
    }

    /// Seals the buffer when it is older than the seal age, and drops ready
    /// files past the maximum age. Called once a second.
    pub fn tick(&self, now_ms: i64) -> Result<(), SpoolError> {
        let mut inner = self.lock();
        self.expire_locked(&mut inner, now_ms);

        if inner.opened_ms.is_some_and(|t| now_ms - t >= inner.limits.seal_ms) {
            self.seal_locked(&mut inner, now_ms)?;
        }

        Ok(())
    }

    /// Seals the buffer now (container lines are acknowledged to the
    /// helper only once they are on disk).
    pub fn seal(&self, now_ms: i64) -> Result<(), SpoolError> {
        self.seal_named(now_ms).map(drop)
    }

    /// [`seal`](Self::seal), returning the new file's stem (`None` when the
    /// buffer was empty).
    pub fn seal_named(&self, now_ms: i64) -> Result<Option<String>, SpoolError> {
        let mut inner = self.lock();
        let before = inner.ready.back().map(|f| f.stem.clone());
        self.seal_locked(&mut inner, now_ms)?;
        let after = inner.ready.back().map(|f| f.stem.clone());

        Ok(after.filter(|a| Some(a) != before.as_ref()))
    }

    /// Whether `stem` is still waiting for upload.
    #[must_use]
    pub fn contains(&self, stem: &str) -> bool {
        self.lock().ready.iter().any(|f| f.stem == stem)
    }

    fn seal_locked(&self, inner: &mut Inner, now_ms: i64) -> Result<(), SpoolError> {
        if inner.buf.is_empty() {
            return Ok(());
        }

        let counts = std::mem::take(&mut inner.counts);
        let created = inner.opened_ms.take().unwrap_or(now_ms);
        let raw = inner.buf.len() as u64;

        // Make room first: the cap counts what is about to be written.
        let limits = inner.limits;
        self.enforce_cap_locked(inner, raw.min(limits.max_bytes));

        while self.below_floor(&limits) {
            if !self.drop_oldest_locked(inner) {
                break;
            }
        }

        if self.below_floor(&limits) {
            self.count_drop(raw);
            inner.buf.clear();

            return Err(SpoolError::DiskLow);
        }

        let name = FileName::new(self.node);
        let stem = name.stem();
        let header = FileHeader { v: VERSION, node: self.node.to_string(), created, counts };
        let result = self.write_file(&stem, &header, &inner.buf, limits.level);
        inner.buf.clear();

        if inner.buf.capacity() as u64 > limits.seal_bytes.saturating_mul(2) {
            inner.buf.shrink_to(usize::try_from(limits.seal_bytes).unwrap_or(usize::MAX));
        }

        match result {
            Ok(f) => {
                inner.ready_bytes += f.bytes;
                inner.ready.push_back(f);
                self.enforce_cap_locked(inner, 0);
                self.sealed.notify_one();
                Ok(())
            }
            Err(e) => {
                self.count_drop(raw);
                Err(e.into())
            }
        }
    }

    /// Writes `<stem>.tmp`, fsyncs it, renames it ready and syncs the folder.
    fn write_file(&self, stem: &str, header: &FileHeader, rows: &[u8], level: i32) -> io::Result<ReadyFile> {
        let tmp = self.dir.join(file_name(stem, TMP));
        let ready = self.dir.join(file_name(stem, READY));
        let write = || -> io::Result<u64> {
            let file = File::create(&tmp)?;
            let mut enc = zstd::stream::write::Encoder::new(io::BufWriter::new(file), level)?;
            enc.include_checksum(true)?;
            serde_json::to_writer(&mut enc, header).map_err(io::Error::other)?;
            enc.write_all(b"\n")?;
            enc.write_all(rows)?;
            let file = enc.finish()?.into_inner().map_err(io::IntoInnerError::into_error)?;
            file.sync_all()?;
            Ok(file.metadata()?.len())
        };

        let bytes = match write() {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        };

        fs::rename(&tmp, &ready)?;
        sync_dir(&self.dir)?;
        let id = FileName::parse(stem).map(|n| n.id).unwrap_or_default();

        Ok(ReadyFile {
            stem: stem.to_owned(),
            path: ready,
            bytes,
            created_ms: created_ms(&id).unwrap_or(header.created),
        })
    }
}

/// An [`AppLog`] row as the listener writes it (for tests and fleet-sim).
#[must_use]
pub fn app_log_row(key_hash: &str, body: &str, ts: i64) -> Row {
    Row::Log(AppLog { key: key_hash.into(), ts, fmt: BodyFormat::Raw, body: body.into() })
}
