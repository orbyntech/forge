//! Temporary archives in Forge's store: naming, reading, deleting and pruning.

use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};
use crate::files::{FileIo, Fs, Ops, b64, now_ms, read_range};

/// Temporary archives older than this are removed.
const TEMP_MAX_AGE_MS: i64 = 60 * 60 * 1000;

impl<F: Fs> Ops<'_, F> {
    /// Binds a temporary archive to the root it was made from: the store is
    /// shared by every root of the node, so an id only opens through the
    /// same root (the control plane also binds it to its creator).
    pub(super) fn temp_tag(&self) -> String {
        let spec = serde_json::to_string(self.spec).unwrap_or_default();
        let d = ring::digest::digest(&ring::digest::SHA256, spec.as_bytes());

        d.as_ref()[..6].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn own_temp(&self, id: &str) -> AgentResult<()> {
        match id.rsplit_once('-') {
            Some((_, tag)) if tag == self.temp_tag() => Ok(()),
            _ => Err(AgentError::not_found("that archive is gone")),
        }
    }

    pub(crate) fn temp_read(&self, id: &str, offset: u64, length: u32) -> AgentResult<Value> {
        self.own_temp(id)?;
        let store = self.fs.store("tmp")?;
        let (names, _, _) = store.read_dir(&[])?;
        let name = names
            .into_iter()
            .find(|n| n.starts_with(&format!("{id}.")) && !n.ends_with(".part"))
            .ok_or_else(|| AgentError::not_found("that archive is gone"))?;
        let ext = name.split_once('.').map_or("zip", |(_, e)| e).to_owned();
        let f = store.open_read(&[name])?;
        let m = f.meta()?;
        let data = read_range(&f, offset, m.size.saturating_sub(offset).min(u64::from(length)))?;

        Ok(json!({
            "ext": ext,
            "offset": offset,
            "length": data.len(),
            "size": m.size,
            "eof": offset + data.len() as u64 >= m.size,
            "content_b64": base64::Engine::encode(&b64(), &data),
        }))
    }

    pub(crate) fn temp_delete(&self, id: &str) -> AgentResult<Value> {
        self.own_temp(id)?;
        let store = self.fs.store("tmp")?;
        let (names, _, _) = store.read_dir(&[])?;

        for n in names.into_iter().filter(|n| n.starts_with(&format!("{id}."))) {
            let _ = store.remove_file(&[n]);
        }

        Ok(json!({ "deleted": true }))
    }
}

/// Removes temporary archives older than an hour.
pub(super) fn prune_temp<F: Fs>(store: &F) {
    let Ok((names, _, _)) = store.read_dir(&[]) else { return };
    let cutoff = now_ms() - TEMP_MAX_AGE_MS;

    for n in names {
        if let Ok(m) = store.stat(std::slice::from_ref(&n))
            && m.modified_ms < cutoff
        {
            let _ = store.remove_file(&[n]);
        }
    }
}
