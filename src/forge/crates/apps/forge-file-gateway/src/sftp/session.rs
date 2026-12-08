//! The per-channel SFTP session state and its file-service helpers.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use forge_core::files::{FileEntry, FileOp, FilePath, MAX_CHUNK_BYTES, MAX_READ_BYTES, RootKind, RootSpec};
use forge_files::{Actor, Audit, FileService};
use russh_sftp::protocol::{FileAttributes, StatusCode};
use serde_json::Value;

use super::error::{R, err};
use super::paths::{attrs, dir_attrs, normalize, root_name};

/// Usage is recorded at least every this many bytes.
const USAGE_EVERY: u64 = 4 * 1024 * 1024;
/// Node operations sent together in a transfer: upload chunks per batch and
/// reads ahead (issue #15). Each round trip over the agent link costs tens
/// of milliseconds, so batching sets the speed; 4 × 256 KiB keeps one
/// heartbeat answer and its results well inside the link's limits.
const BATCH: usize = 4;

pub(super) struct RootView {
    pub(super) name: String,
    pub(super) id: String,
    pub(super) kind: RootKind,
}

pub(super) enum Open {
    Dir {
        listed: bool,
        path: String,
    },
    Read {
        root: String,
        path: FilePath,
        size: u64,
        version: String,
        sent: u64,
        started: Instant,
        /// Read-ahead: bytes fetched from the node at this offset. SFTP
        /// clients read 32 KiB at a time; each node read is a round trip
        /// over the agent link, so the gateway fetches up to
        /// `MAX_READ_BYTES` at once and serves the client from here.
        ahead: Option<(u64, Vec<u8>)>,
    },
    Write(Box<Upload>),
}

pub(super) struct Upload {
    pub(super) root: String,
    pub(super) path: FilePath,
    pub(super) id: String,
    pub(super) buf: Vec<u8>,
    /// Bytes accepted from the client so far.
    pub(super) next: u64,
    /// Bytes sent to the node so far.
    pub(super) sent: u64,
    pub(super) hash: ring::digest::Context,
}

pub(crate) struct SftpSession {
    pub(super) files: Arc<FileService>,
    pub(super) actor: Actor,
    pub(super) server: forge_core::ServerId,
    pub(super) roots: Vec<RootView>,
    pub(super) write: bool,
    pub(super) delete: bool,
    pub(super) bandwidth: Option<u64>,
    pub(super) handles: HashMap<String, Open>,
    pub(super) next_handle: u64,
    pub(super) unrecorded: u64,
}

impl SftpSession {
    /// A session for a grant actor (`None` for anything else).
    pub(crate) async fn new(files: Arc<FileService>, actor: Actor) -> Option<Self> {
        let Actor::Grant { grant, .. } = &actor else { return None };
        let (server, write, delete) = (grant.server_id, grant.write, grant.delete);
        let bandwidth = grant.bandwidth_kbps.map(|k| u64::from(k) * 1024);
        let ids = grant.roots.clone();

        // Labels from the roots the grant covers and its creator still sees.
        let known = files.roots(&actor, server).await.map(|(_, r)| r).unwrap_or_default();
        let mut roots: Vec<RootView> = Vec::new();

        for id in ids {
            let Some(r) = known.iter().find(|r| r.id == id) else { continue };
            let taken: Vec<String> = roots.iter().map(|x| x.name.clone()).collect();
            roots.push(RootView { name: root_name(&r.label, &r.id, r.kind, &taken), id: r.id.clone(), kind: r.kind });
        }

        Some(Self {
            files,
            actor,
            server,
            roots,
            write,
            delete,
            bandwidth,
            handles: HashMap::new(),
            next_handle: 0,
            unrecorded: 0,
        })
    }

    /// `(root id, path inside it)` for a client path; `None` for `/`.
    pub(super) fn locate(&self, client: &str) -> R<Option<(String, FilePath, RootKind)>> {
        let norm = normalize(client);
        let mut it = norm.splitn(3, '/').skip(1);
        let Some(first) = it.next().filter(|f| !f.is_empty()) else { return Ok(None) };
        let root =
            self.roots.iter().find(|r| r.name == first).ok_or_else(|| err(StatusCode::NoSuchFile, "no such folder"))?;
        let rest = it.next().unwrap_or("");
        let path = FilePath::parse(&format!("/{rest}")).map_err(|e| err(StatusCode::Failure, e))?;

        Ok(Some((root.id.clone(), path, root.kind)))
    }

    pub(super) async fn run(&self, root: &str, op: FileOp) -> R<Value> {
        Ok(self.files.run(&self.actor, self.server, root, op, Audit::Skip).await?)
    }

    pub(super) async fn audit(&self, action: &str, details: Value) {
        self.files.audit(&self.actor, self.server, action, details).await;
    }

    pub(super) async fn stat(&self, client: &str) -> R<FileAttributes> {
        let Some((root, path, _)) = self.locate(client)? else { return Ok(dir_attrs()) };
        if path.is_root() {
            return Ok(dir_attrs());
        }

        let out = self.run(&root, FileOp::Stat { root: RootSpec::Node, path }).await?;
        let e: FileEntry =
            serde_json::from_value(out["entry"].clone()).map_err(|_| err(StatusCode::Failure, "bad node answer"))?;

        Ok(attrs(&e))
    }

    pub(super) fn handle(&mut self, open: Open) -> String {
        self.next_handle += 1;
        let h = format!("h{}", self.next_handle);
        self.handles.insert(h.clone(), open);

        h
    }

    /// Keeps a session under its bandwidth cap.
    pub(super) async fn pace(&self, started: Instant, total: u64) {
        if let Some(bps) = self.bandwidth {
            let due = Duration::from_secs_f64(total as f64 / bps as f64);
            let spent = started.elapsed();
            if due > spent {
                tokio::time::sleep(due - spent).await;
            }
        }
    }

    pub(super) async fn record_usage(&mut self, bytes: u64, force: bool) {
        self.unrecorded += bytes;

        if self.unrecorded > 0 && (force || self.unrecorded >= USAGE_EVERY) {
            self.files.grant_usage(&self.actor, self.unrecorded).await;
            self.unrecorded = 0;
        }
    }

    /// Sends buffered upload bytes to the node in `MAX_CHUNK_BYTES` chunks,
    /// up to [`BATCH`] per round trip (written in order on the node).
    pub(super) async fn flush(&mut self, up: &mut Upload, all: bool) -> R<()> {
        while up.buf.len() >= MAX_CHUNK_BYTES * BATCH || (all && !up.buf.is_empty()) {
            let take = up.buf.len().min(MAX_CHUNK_BYTES * BATCH);
            let bytes: Vec<u8> = up.buf.drain(..take).collect();
            let chunks: Vec<&[u8]> = bytes.chunks(MAX_CHUNK_BYTES).collect();
            self.files.upload_chunks(&self.actor, &up.id, up.sent, &chunks).await?;
            up.sent += take as u64;
        }

        Ok(())
    }

    /// Up to [`BATCH`] consecutive reads from `offset` in one round trip,
    /// joined; stops at the first short read (end of file).
    pub(super) async fn read_ahead(&self, root: &str, path: &FilePath, version: &str, offset: u64) -> R<Vec<u8>> {
        let ops: Vec<FileOp> = (0..BATCH as u64)
            .map(|i| FileOp::Read {
                root: RootSpec::Node,
                path: path.clone(),
                offset: offset + i * u64::from(MAX_READ_BYTES),
                length: MAX_READ_BYTES,
                version: Some(version.to_owned()),
            })
            .collect();
        let mut out = Vec::new();

        for (i, r) in self.files.run_many(&self.actor, self.server, root, ops).await.into_iter().enumerate() {
            let v = match r {
                Ok(v) => v,
                // Past the end of the file: what came before is the answer.
                Err(_) if i > 0 => break,
                Err(e) => return Err(e.into()),
            };

            let data = base64::engine::general_purpose::STANDARD
                .decode(v["content_b64"].as_str().unwrap_or_default())
                .map_err(|_| err(StatusCode::Failure, "bad node answer"))?;
            let short = data.len() < MAX_READ_BYTES as usize;
            out.extend_from_slice(&data);

            if short {
                break;
            }
        }

        Ok(out)
    }
}

/// The client's `[offset, offset + want)` from read-ahead bytes fetched at
/// `at`, if they cover the start of it (a short tail is fine: the client
/// asks again for the rest).
pub(super) fn slice_ahead(at: u64, buf: &[u8], offset: u64, want: usize) -> Option<Vec<u8>> {
    let start = usize::try_from(offset.checked_sub(at)?).ok()?;
    if start >= buf.len() {
        return None;
    }

    Some(buf[start..buf.len().min(start + want)].to_vec())
}
