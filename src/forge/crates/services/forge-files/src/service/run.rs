//! Running file operations on a node, singly and in batches, and saving edited files.

use forge_core::ServerId;
use forge_core::files::{EDITABLE_BYTES, FileOp, FilePath, MAX_CHUNK_BYTES, Overwrite, RootSpec};
use forge_core::model::AuditOutcome;
use serde_json::{Value, json};

use crate::{Actor, Audit, FileError, FileResult, FileService, SearchSlot, audit_name, b64, node_error, random_hex};

impl FileService {
    /// Records one event for a series of calls the caller ran with
    /// [`Audit::Skip`] (a download made of many reads).
    pub async fn audit(&self, actor: &Actor, server_id: ServerId, action: &str, details: Value) {
        if let Ok(server) = self.server(server_id).await {
            self.record(actor, action, &server, AuditOutcome::Success, details).await;
        }
    }

    /// Runs one operation for `actor` on `root_id` of a server.
    pub async fn run(
        &self,
        actor: &Actor,
        server_id: ServerId,
        root_id: &str,
        op: FileOp,
        audit: Audit,
    ) -> FileResult<Value> {
        let server = self.server(server_id).await?;
        let name = audit_name(&op);
        let (op, root) = self.prepare(actor, &server, root_id, op).await?;
        let _slot = if matches!(op, FileOp::Search { .. }) {
            let key = (actor.key(), server.id);
            let mut set = self.searches.lock().map_err(|_| FileError::Internal("lock poisoned".into()))?;
            if !set.insert(key.clone()) {
                return Err(FileError::Busy("a search of yours is already running on this node".into()));
            }

            Some(SearchSlot { set: &self.searches, key })
        } else {
            None
        };

        let result = self.call(actor, &server, &op).await;
        match (&op, &result) {
            (FileOp::Compress { dest: None, .. }, Ok(v)) => {
                if let Some(id) = v["temp_id"].as_str() {
                    self.remember_archive(actor, server.id, &root.id, id);
                }
            }
            (FileOp::TempDelete { id, .. }, Ok(_)) => {
                if let Ok(mut m) = self.archives.lock() {
                    m.remove(id);
                }
            }
            _ => {}
        }

        if audit == Audit::Record {
            match &result {
                Ok(v) => {
                    self.record(actor, name, &server, AuditOutcome::Success, Self::details(&root, &op, Some(v))).await
                }
                Err(FileError::Denied(m)) => self.denied(actor, name, &server, m).await,
                Err(e) if op.mutates() => {
                    let mut d = Self::details(&root, &op, None);
                    d["error"] = json!(e.to_string());
                    self.record(actor, name, &server, AuditOutcome::Failure, d).await;
                }
                Err(_) => {}
            }
        }

        result
    }

    /// Several operations on one root in one round trip, run in order; each
    /// is authorized like [`Self::run`]. For transfers (reads ahead); not
    /// audited per call.
    pub async fn run_many(
        &self,
        actor: &Actor,
        server_id: ServerId,
        root_id: &str,
        ops: Vec<FileOp>,
    ) -> Vec<FileResult<Value>> {
        let server = match self.server(server_id).await {
            Ok(s) => s,
            Err(e) => return vec![Err(e)],
        };

        let mut prepared = Vec::with_capacity(ops.len());

        for op in ops {
            match self.prepare(actor, &server, root_id, op).await {
                Ok((op, _)) => prepared.push(op),
                Err(e) => return vec![Err(e)],
            }
        }

        self.transport
            .call_many(server.id, &actor.key(), &prepared)
            .await
            .into_iter()
            .map(|r| r.map_err(|e| node_error(&e)))
            .collect()
    }

    /// Saves editor content: a new file with `version: None`, otherwise only
    /// if the file is still at `version` (conflict otherwise).
    pub async fn save(
        &self,
        actor: &Actor,
        server_id: ServerId,
        root_id: &str,
        path: FilePath,
        content: &[u8],
        version: Option<String>,
    ) -> FileResult<Value> {
        if content.len() as u64 > EDITABLE_BYTES {
            return Err(FileError::TooLarge("the editor saves files up to 2 MB; upload larger files".into()));
        }

        let server = self.server(server_id).await?;
        let id = random_hex(16);
        let mut offset = 0usize;

        loop {
            let end = (offset + MAX_CHUNK_BYTES).min(content.len());
            let op = FileOp::UploadChunk {
                root: RootSpec::Node,
                path: path.clone(),
                upload: id.clone(),
                offset: offset as u64,
                data_b64: b64(&content[offset..end]),
            };
            let (op, _) = self.prepare(actor, &server, root_id, op).await?;
            self.call(actor, &server, &op).await?;
            offset = end;

            if offset >= content.len() {
                break;
            }
        }

        let sha = ring::digest::digest(&ring::digest::SHA256, content);
        let overwrite = version.map_or(Overwrite::Never, |version| Overwrite::IfVersion { version });
        let op = FileOp::UploadCommit {
            root: RootSpec::Node,
            path: path.clone(),
            upload: id.clone(),
            size: content.len() as u64,
            sha256: sha.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
            overwrite,
        };
        let result = self.run(actor, server_id, root_id, op, Audit::Record).await;
        if result.is_err() {
            let abort = FileOp::UploadAbort { root: RootSpec::Node, path, upload: id };
            if let Ok((abort, _)) = self.prepare(actor, &server, root_id, abort).await {
                let _ = self.call(actor, &server, &abort).await;
            }
        }

        result
    }
}
