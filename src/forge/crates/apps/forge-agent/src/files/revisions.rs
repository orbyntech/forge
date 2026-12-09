//! Revisions kept before a file is overwritten, listed and read back.

use base64::Engine as _;
use forge_core::files::{FilePath, MAX_REVISIONS};
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

use super::{FileIo, FilesError, Fs, Ops, REVISION_DAYS, b64, c, copy_file, hex, now_ms, random_id, read_range, with};

impl<'a, F: Fs> Ops<'a, F> {
    /// Directory in the revision store for one file of one root.
    fn revision_key(&self, path: &FilePath) -> String {
        hex(ring::digest::digest(&ring::digest::SHA256, self.lock_key(path).as_bytes()).as_ref())
    }

    pub(super) fn save_revision(&self, path: &FilePath) -> AgentResult<()> {
        let store = self.fs.store("revisions")?;
        let key = self.revision_key(path);
        match store.mkdir(std::slice::from_ref(&key)) {
            Ok(()) | Err(FilesError::DestinationExists) => {}
            Err(e) => return Err(AgentError::from(e)),
        }

        copy_file(
            self.fs,
            c(path),
            &store,
            &with(std::slice::from_ref(&key), format!("{}-{}", now_ms(), random_id())),
            false,
        )?;
        let (mut names, _, _) = store.read_dir(std::slice::from_ref(&key))?;
        names.sort_unstable_by(|a, b| b.cmp(a));
        let cutoff = now_ms() - REVISION_DAYS * 86_400_000;

        for (i, n) in names.iter().enumerate() {
            let ts: i64 = n.split('-').next().and_then(|t| t.parse().ok()).unwrap_or(0);
            if i >= MAX_REVISIONS || ts < cutoff {
                let _ = store.remove_file(&with(std::slice::from_ref(&key), n.clone()));
            }
        }

        Ok(())
    }

    pub(super) fn revisions(&self, path: &FilePath) -> AgentResult<Value> {
        if self.container {
            return Ok(json!({ "path": path.to_string(), "revisions": [] }));
        }

        let store = self.fs.store("revisions")?;
        let key = self.revision_key(path);
        let (mut names, _, _) = store.read_dir(std::slice::from_ref(&key)).unwrap_or_default();
        names.sort_unstable_by(|a, b| b.cmp(a));
        let revs: Vec<Value> = names
            .into_iter()
            .filter_map(|n| {
                let m = store.stat(&with(std::slice::from_ref(&key), n.clone())).ok()?;
                let ts: i64 = n.split('-').next()?.parse().ok()?;
                Some(json!({ "id": n, "saved_at": ts, "size": m.size }))
            })
            .collect();

        Ok(json!({ "path": path.to_string(), "revisions": revs }))
    }

    pub(super) fn revision_read(&self, path: &FilePath, rev: &str, offset: u64, length: u32) -> AgentResult<Value> {
        let store = self.fs.store("revisions")?;
        let f = store
            .open_read(&with(&[self.revision_key(path)], rev))
            .map_err(|_| AgentError::not_found("that revision does not exist"))?;
        let m = f.meta()?;
        let data = read_range(&f, offset, m.size.saturating_sub(offset).min(u64::from(length)))?;

        Ok(json!({
            "path": path.to_string(),
            "revision": rev,
            "offset": offset,
            "length": data.len(),
            "size": m.size,
            "eof": offset + data.len() as u64 >= m.size,
            "content_b64": b64().encode(&data),
        }))
    }
}
