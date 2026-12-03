//! Resumable, ordered chunked uploads.

use std::sync::Arc;

use forge_core::files::{FileOp, FilePath, FileUpload, MAX_CHUNK_BYTES, NODE_ROOT, Overwrite, RootSpec};
use forge_core::{ServerId, Timestamp};
use serde_json::Value;

use crate::{
    Actor, Audit, FileError, FileResult, FileService, GATE_WAIT, MAX_UPLOAD_BYTES, MAX_WAITING_BYTES, UPLOAD_PARALLEL,
    UPLOAD_TTL_MS, UploadGate, Waiting, b64, node_error, random_hex,
};

impl FileService {
    /// Starts a resumable upload to `path` in a root.
    pub async fn begin_upload(
        &self,
        actor: &Actor,
        server_id: ServerId,
        root_id: &str,
        path: FilePath,
        size: u64,
        overwrite: Overwrite,
    ) -> FileResult<FileUpload> {
        if size > MAX_UPLOAD_BYTES {
            return Err(FileError::TooLarge("uploads are limited to 50 GiB".into()));
        }

        let server = self.server(server_id).await?;
        let id = random_hex(16);
        let probe = FileOp::UploadStatus { root: RootSpec::Node, path: path.clone(), upload: id.clone() };
        let (_, root) = self.prepare(actor, &server, root_id, probe).await?;

        // Refuse before any byte is sent when the target exists and must not
        // be replaced (F-08). The node checks again at commit.
        if overwrite == Overwrite::Never {
            let stat = FileOp::Stat { root: root.spec.clone(), path: path.clone() };
            if self.call(actor, &server, &stat).await.is_ok() {
                return Err(FileError::Conflict(format!(
                    "`{path}` already exists; upload with overwrite to replace it"
                )));
            }
        }

        let now = self.clock.now();
        let up = FileUpload {
            id,
            workspace_id: server.workspace_id,
            server_id,
            root_id: root.id,
            path,
            size,
            received: 0,
            overwrite,
            created_by: actor.key(),
            created_at: now,
            expires_at: Timestamp(now.0 + UPLOAD_TTL_MS),
        };
        self.repo.put_upload(&up).await.map_err(|e| FileError::Internal(e.to_string()))?;

        Ok(up)
    }

    /// The caller's own, unexpired upload.
    pub(crate) async fn upload(&self, actor: &Actor, id: &str) -> FileResult<FileUpload> {
        let up = self
            .repo
            .get_upload(id)
            .await
            .map_err(|e| FileError::Internal(e.to_string()))?
            .filter(|u| u.created_by == actor.key())
            .ok_or_else(|| FileError::NotFound("upload not found".into()))?;

        if up.expires_at.0 < self.clock.now().0 {
            return Err(FileError::NotFound("the upload has expired; start it again".into()));
        }

        Ok(up)
    }

    pub(crate) fn gate(&self, id: &str) -> Option<Arc<UploadGate>> {
        let mut gates = self.gates.lock().ok()?;
        if gates.len() > 4096 {
            gates.retain(|_, g| Arc::strong_count(g) > 1);
        }

        Some(gates.entry(id.to_owned()).or_default().clone())
    }

    pub(crate) fn forget_gate(&self, id: &str) {
        if let Ok(mut gates) = self.gates.lock() {
            gates.remove(id);
        }
    }

    /// Writes one chunk. Permissions are checked again on every chunk.
    /// Chunks of one upload may arrive together (up to [`UPLOAD_PARALLEL`]):
    /// each waits until the node holds every byte before it, then goes out at
    /// once, so they reach the node in order.
    pub async fn upload_chunk(&self, actor: &Actor, id: &str, offset: u64, data: &[u8]) -> FileResult<u64> {
        // Before any waiting: only the upload's owner, only within its size,
        // so strangers and bad offsets fail at once and never hold a slot.
        let up = self.upload(actor, id).await?;

        if data.len() > forge_core::files::API_TRANSFER_BYTES {
            return Err(FileError::TooLarge(format!(
                "chunks are limited to {} bytes",
                forge_core::files::API_TRANSFER_BYTES
            )));
        }

        if offset + data.len() as u64 > up.size {
            return Err(FileError::Invalid("the chunk goes past the announced size".into()));
        }

        let Some(gate) = self.gate(&up.id) else { return self.upload_chunk_now(actor, id, offset, data).await };
        let deadline = tokio::time::Instant::now() + GATE_WAIT;
        let mut place: Option<Waiting<'_>> = None;

        loop {
            let mut next = gate.next.lock().await;
            let expected = match *next {
                Some(n) => n,
                None => self.upload(actor, id).await?.received,
            };

            // In order, or a retry of bytes the node already has (it skips those).
            if offset <= expected {
                drop(place);
                let r = self.upload_chunk_now(actor, id, offset, data).await;
                *next = r.as_ref().ok().copied();
                gate.moved.notify_waiters();

                return r;
            }

            if place.is_none() {
                place = Some(self.wait_slot(&gate, data.len())?);
            }

            let moved = gate.moved.notified();
            tokio::pin!(moved);
            moved.as_mut().enable();
            drop(next);

            if tokio::time::timeout_at(deadline, moved).await.is_err() {
                return Err(FileError::Conflict(format!(
                    "the upload is at byte {expected}, not {offset}; send the earlier chunks first"
                )));
            }
        }
    }

    /// A place among the chunks waiting for earlier ones: at most
    /// [`UPLOAD_PARALLEL`] per upload and [`MAX_WAITING_BYTES`] in all;
    /// beyond that the chunk is refused at once.
    pub(crate) fn wait_slot<'a>(&'a self, gate: &'a UploadGate, bytes: usize) -> FileResult<Waiting<'a>> {
        use std::sync::atomic::Ordering;

        if gate.waiting.fetch_add(1, Ordering::SeqCst) >= UPLOAD_PARALLEL {
            gate.waiting.fetch_sub(1, Ordering::SeqCst);
            return Err(FileError::Busy(format!(
                "at most {UPLOAD_PARALLEL} chunks of an upload may wait for earlier ones; send fewer at once"
            )));
        }

        if self.waiting_bytes.fetch_add(bytes, Ordering::SeqCst) + bytes > MAX_WAITING_BYTES {
            self.waiting_bytes.fetch_sub(bytes, Ordering::SeqCst);
            gate.waiting.fetch_sub(1, Ordering::SeqCst);

            return Err(FileError::Busy("too many upload chunks are waiting on this server; try again".into()));
        }

        Ok(Waiting { gate, total: &self.waiting_bytes, bytes })
    }

    pub(crate) async fn upload_chunk_now(&self, actor: &Actor, id: &str, offset: u64, data: &[u8]) -> FileResult<u64> {
        // Up to `API_TRANSFER_BYTES` from a client: node-sized chunks in one round trip.
        if data.len() > MAX_CHUNK_BYTES && data.len() <= forge_core::files::API_TRANSFER_BYTES {
            let chunks: Vec<&[u8]> = data.chunks(MAX_CHUNK_BYTES).collect();
            return self.upload_chunks(actor, id, offset, &chunks).await;
        }

        if data.len() > MAX_CHUNK_BYTES {
            return Err(FileError::TooLarge(format!(
                "chunks are limited to {} bytes",
                forge_core::files::API_TRANSFER_BYTES
            )));
        }

        let mut up = self.upload(actor, id).await?;
        if offset + data.len() as u64 > up.size {
            return Err(FileError::Invalid("the chunk goes past the announced size".into()));
        }

        let op = FileOp::UploadChunk {
            root: RootSpec::Node,
            path: up.path.clone(),
            upload: up.id.clone(),
            offset,
            data_b64: b64(data),
        };
        let server = self.server(up.server_id).await?;
        let (op, _) = self.prepare(actor, &server, &up.root_id, op).await?;
        let out = self.call(actor, &server, &op).await?;
        up.received = out["received"].as_u64().unwrap_or(offset + data.len() as u64);
        self.repo.put_upload(&up).await.map_err(|e| FileError::Internal(e.to_string()))?;

        Ok(up.received)
    }

    /// Several consecutive chunks of an upload in one round trip to the node
    /// (issue #15): queued in order and written in order there. Returns the
    /// bytes the node holds afterwards.
    pub async fn upload_chunks(&self, actor: &Actor, id: &str, offset: u64, chunks: &[&[u8]]) -> FileResult<u64> {
        if chunks.iter().any(|c| c.len() > MAX_CHUNK_BYTES) {
            return Err(FileError::TooLarge(format!("chunks are limited to {MAX_CHUNK_BYTES} bytes")));
        }

        let mut up = self.upload(actor, id).await?;
        let total: u64 = chunks.iter().map(|c| c.len() as u64).sum();
        if offset + total > up.size {
            return Err(FileError::Invalid("the chunk goes past the announced size".into()));
        }

        let server = self.server(up.server_id).await?;
        let mut ops = Vec::with_capacity(chunks.len());
        let mut at = offset;

        for c in chunks {
            let op = FileOp::UploadChunk {
                root: RootSpec::Node,
                path: up.path.clone(),
                upload: up.id.clone(),
                offset: at,
                data_b64: b64(c),
            };
            ops.push(self.prepare(actor, &server, &up.root_id, op).await?.0);
            at += c.len() as u64;
        }

        let results = self.transport.call_many(server.id, &actor.key(), &ops).await;
        let mut received = offset;

        for r in results {
            let out = r.map_err(|e| node_error(&e))?;
            received = out["received"].as_u64().unwrap_or(received);
        }

        up.received = received;
        self.repo.put_upload(&up).await.map_err(|e| FileError::Internal(e.to_string()))?;

        Ok(up.received)
    }

    /// The upload session and the bytes the node holds (for resuming).
    pub async fn upload_status(&self, actor: &Actor, id: &str) -> FileResult<(FileUpload, u64)> {
        let up = self.upload(actor, id).await?;
        let server = self.server(up.server_id).await?;
        let op = FileOp::UploadStatus { root: RootSpec::Node, path: up.path.clone(), upload: up.id.clone() };
        let (op, _) = self.prepare(actor, &server, &up.root_id, op).await?;
        let out = self.call(actor, &server, &op).await?;
        let received = out["received"].as_u64().unwrap_or(0);

        Ok((up, received))
    }

    /// Verifies and moves a finished upload into place.
    pub async fn commit_upload(&self, actor: &Actor, id: &str, sha256: &str) -> FileResult<Value> {
        let r = self.commit_upload_sized(actor, id, None, sha256).await;
        if r.is_ok() {
            self.forget_gate(id);
        }

        r
    }

    /// [`FileService::commit_upload`] for uploads whose final size is known
    /// only at the end (SFTP): `size` replaces the announced maximum.
    pub async fn commit_upload_sized(
        &self,
        actor: &Actor,
        id: &str,
        size: Option<u64>,
        sha256: &str,
    ) -> FileResult<Value> {
        let mut up = self.upload(actor, id).await?;

        if let Some(size) = size {
            if size > up.size {
                return Err(FileError::Invalid("the upload is larger than announced".into()));
            }

            up.size = size;
        }

        let op = FileOp::UploadCommit {
            root: RootSpec::Node,
            path: up.path.clone(),
            upload: up.id.clone(),
            size: up.size,
            sha256: sha256.to_owned(),
            overwrite: up.overwrite.clone(),
        };

        let out = match self.run(actor, up.server_id, &up.root_id, op, Audit::Record).await {
            Ok(out) => out,
            Err(e) => {
                // A conflict cannot be resumed: the node has removed the
                // partial file, so the session goes too (F-08).
                if matches!(e, FileError::Conflict(_)) {
                    let _ = self.repo.delete_upload(&up.id).await;
                    self.forget_gate(&up.id);
                }

                return Err(e);
            }
        };

        let _ = self.repo.delete_upload(&up.id).await;

        Ok(out)
    }

    /// Aborts an upload and discards what was received.
    pub async fn abort_upload(&self, actor: &Actor, id: &str) -> FileResult<()> {
        let up = self.upload(actor, id).await?;
        self.forget_gate(&up.id);
        let op = FileOp::UploadAbort { root: RootSpec::Node, path: up.path.clone(), upload: up.id.clone() };

        // The partial file is removed best-effort; the session goes either way.
        let _ = self.run(actor, up.server_id, &up.root_id, op, Audit::Record).await;

        self.repo.delete_upload(&up.id).await.map_err(|e| FileError::Internal(e.to_string()))
    }

    /// Removes expired upload sessions and their partial files.
    pub async fn cleanup_uploads(&self) -> usize {
        let Ok(expired) = self.repo.expired_uploads(self.clock.now()).await else { return 0 };
        let mut n = 0;

        for up in expired {
            let spec = match up.root_id.as_str() {
                NODE_ROOT => Some(RootSpec::Node),
                id => self.repo.get_root(id).await.ok().flatten().map(|r| r.spec),
            };

            if let Some(spec) = spec {
                let op = FileOp::UploadAbort { root: spec, path: up.path.clone(), upload: up.id.clone() };

                // Offline nodes keep the partial file until the next sweep.
                if self.transport.call(up.server_id, "system:file-cleanup", &op).await.is_err() {
                    continue;
                }
            }

            if self.repo.delete_upload(&up.id).await.is_ok() {
                n += 1;
            }
        }

        n
    }
}
