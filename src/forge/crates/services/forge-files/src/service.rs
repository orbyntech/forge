//! The file service: its state, construction and the authorize, resolve and call steps every use case shares.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use forge_core::files::{
    FileOp, FileRepository, FileTransport, NODE_ROOT, NodeOs, RootSpec, protected_reason, protected_within,
};
use forge_core::model::{AgentStatus, AuditEvent, AuditOutcome, Server};
use forge_core::ports::{AuditRecorder, Authorizer, ServerRepository};
use forge_core::{Action, Clock, DomainError, EntityKind, EntityRef, ServerId};
use serde_json::{Value, json};

mod read;
mod roots;
mod run;
mod upload;

use crate::{ARCHIVE_TTL_MS, Actor, FileError, FileResult, Resolved, actions_for, audit_name, node_error};

/// Who made a temporary archive, where, and until when it may be read.
#[derive(Debug, Clone)]
pub(crate) struct ArchiveOwner {
    pub(crate) actor: String,
    pub(crate) server: ServerId,
    pub(crate) root: String,
    pub(crate) expires_at: i64,
}

/// File browsing and transfer on nodes, authorized per operation.
#[derive(Debug)]
pub struct FileService {
    pub(crate) repo: Arc<dyn FileRepository>,
    pub(crate) servers: Arc<dyn ServerRepository>,
    pub(crate) authz: Arc<dyn Authorizer>,
    pub(crate) audit: Arc<dyn AuditRecorder>,
    pub(crate) transport: Arc<dyn FileTransport>,
    pub(crate) clock: Arc<dyn Clock>,
    /// Temporary SFTP access grants (`None`: SFTP access disabled).
    pub(crate) grants: Option<Arc<dyn forge_core::files::FileGrantRepository>>,
    /// Longest grant lifetime, in minutes.
    pub(crate) max_grant_minutes: i64,
    /// Whether grants without an expiry may be issued (`[sftp] allow_never_expiry`).
    pub(crate) allow_never_expiry: bool,
    /// Grant ids whose open SFTP sessions must close now (revoked, password
    /// reset or narrowed). The gateway subscribes.
    pub(crate) grant_drops: tokio::sync::broadcast::Sender<String>,
    /// Running searches, one per caller per node.
    pub(crate) searches: Mutex<HashSet<(String, ServerId)>>,
    /// Temporary archives by id: only their creator, through the same root
    /// of the same server, may read or delete them. Kept in memory: an
    /// archive lives an hour, and one made before a restart is made again.
    pub(crate) archives: Mutex<HashMap<String, ArchiveOwner>>,
    /// Puts concurrent chunk requests of one upload in offset order.
    pub(crate) gates: Mutex<HashMap<String, Arc<UploadGate>>>,
    /// Bytes of chunks waiting for earlier ones, across all uploads.
    pub(crate) waiting_bytes: std::sync::atomic::AtomicUsize,
}

/// Upload requests a client may have in flight at once (issue #15): the
/// server writes them to the node in offset order, so the client's sending
/// overlaps with the node's writing. Advertised as `parallel`.
pub const UPLOAD_PARALLEL: usize = 3;

/// How long a chunk waits for the chunks before it.
pub(crate) const GATE_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// Chunk bytes that may wait for earlier chunks across all uploads at once;
/// each waiting chunk keeps its body in memory.
pub(crate) const MAX_WAITING_BYTES: usize = 64 * 1024 * 1024;

/// The next offset the node expects for one upload, and who waits for it.
#[derive(Debug, Default)]
pub(crate) struct UploadGate {
    pub(crate) next: tokio::sync::Mutex<Option<u64>>,
    pub(crate) moved: tokio::sync::Notify,
    /// Chunks of this upload waiting for earlier ones.
    pub(crate) waiting: std::sync::atomic::AtomicUsize,
}

/// One chunk's place in the waiting counts; released when dropped.
pub(crate) struct Waiting<'a> {
    pub(crate) gate: &'a UploadGate,
    pub(crate) total: &'a std::sync::atomic::AtomicUsize,
    pub(crate) bytes: usize,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        self.gate.waiting.fetch_sub(1, Ordering::SeqCst);
        self.total.fetch_sub(self.bytes, Ordering::SeqCst);
    }
}

/// Releases a search slot when dropped.
pub(crate) struct SearchSlot<'a> {
    pub(crate) set: &'a Mutex<HashSet<(String, ServerId)>>,
    pub(crate) key: (String, ServerId),
}

impl Drop for SearchSlot<'_> {
    fn drop(&mut self) {
        if let Ok(mut s) = self.set.lock() {
            s.remove(&self.key);
        }
    }
}

impl FileService {
    /// Creates the file service.
    #[must_use]
    pub fn new(
        repo: Arc<dyn FileRepository>,
        servers: Arc<dyn ServerRepository>,
        authz: Arc<dyn Authorizer>,
        audit: Arc<dyn AuditRecorder>,
        transport: Arc<dyn FileTransport>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repo,
            servers,
            authz,
            audit,
            transport,
            clock,
            grants: None,
            max_grant_minutes: 7 * 24 * 60,
            allow_never_expiry: false,
            grant_drops: tokio::sync::broadcast::channel(64).0,
            searches: Mutex::new(HashSet::new()),
            archives: Mutex::new(HashMap::new()),
            gates: Mutex::new(HashMap::new()),
            waiting_bytes: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// Whether `actor` made archive `id` on this server and root, and it has
    /// not expired.
    pub(crate) fn owns_archive(&self, actor: &Actor, server: ServerId, root: &str, id: &str) -> bool {
        let now = self.clock.now().0;
        self.archives.lock().is_ok_and(|m| {
            m.get(id)
                .is_some_and(|o| o.actor == actor.key() && o.server == server && o.root == root && now < o.expires_at)
        })
    }

    pub(crate) fn remember_archive(&self, actor: &Actor, server: ServerId, root: &str, id: &str) {
        let now = self.clock.now().0;

        if let Ok(mut m) = self.archives.lock() {
            m.retain(|_, o| now < o.expires_at);
            m.insert(
                id.to_owned(),
                ArchiveOwner { actor: actor.key(), server, root: root.to_owned(), expires_at: now + ARCHIVE_TTL_MS },
            );
        }
    }

    /// Enables temporary SFTP access grants (lifetime capped at `max_hours`).
    #[must_use]
    pub fn with_grants(mut self, repo: Arc<dyn forge_core::files::FileGrantRepository>, max_hours: u32) -> Self {
        self.grants = Some(repo);
        self.max_grant_minutes = i64::from(max_hours.max(1)) * 60;

        self
    }

    /// Allows grants that never expire (`[sftp] allow_never_expiry`).
    #[must_use]
    pub fn with_never_expiry(mut self, allow: bool) -> Self {
        self.allow_never_expiry = allow;
        self
    }

    /// Longest grant lifetime, in minutes.
    #[must_use]
    pub fn max_grant_minutes(&self) -> i64 {
        self.max_grant_minutes
    }

    /// Whether grants without an expiry may be issued at all.
    #[must_use]
    pub fn allow_never_expiry(&self) -> bool {
        self.allow_never_expiry
    }

    /// Grant ids whose open sessions must close at once.
    #[must_use]
    pub fn subscribe_grant_drops(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.grant_drops.subscribe()
    }

    pub(crate) async fn record(
        &self,
        actor: &Actor,
        action: &str,
        server: &Server,
        outcome: AuditOutcome,
        details: Value,
    ) {
        let ev = AuditEvent::new(actor.key(), action, EntityRef::new(EntityKind::Server, server.id), outcome)
            .in_org(Some(server.workspace_id))
            .with_details(details);

        if let Err(e) = self.audit.record(ev).await {
            tracing::error!(error = %e, "audit write failed");
        }
    }

    pub(crate) async fn denied(&self, actor: &Actor, action: &str, server: &Server, reason: &str) {
        self.record(actor, action, server, AuditOutcome::Denied, json!({ "reason": reason })).await;
    }

    pub(crate) async fn server(&self, id: ServerId) -> FileResult<Server> {
        let s = self.servers.get_server(id).await.map_err(|_| FileError::NotFound("server not found".into()))?;
        if s.status == AgentStatus::Revoked {
            return Err(FileError::Conflict("the server is revoked".into()));
        }

        Ok(s)
    }

    pub(crate) async fn can(&self, actor: &Actor, action: Action, server: ServerId) -> bool {
        self.authz.is_allowed(&actor.request(action, server)).await
    }

    /// Authorizes `action`; a refusal is audited.
    pub(crate) async fn require(&self, actor: &Actor, action: Action, server: &Server) -> FileResult<()> {
        match self.authz.authorize(&actor.request(action, server.id)).await {
            Ok(()) => Ok(()),
            Err(e) => {
                self.denied(actor, action.as_str(), server, &e.to_string()).await;

                // The authorizer names a missing MFA check with its own variant (#284).
                if matches!(e, DomainError::StepUpRequired(_)) {
                    Err(FileError::StepUp(format!("`{action}` needs a recent MFA check")))
                } else {
                    Err(FileError::Denied(format!("not allowed: `{action}` on this server")))
                }
            }
        }
    }

    pub(crate) async fn resolve(&self, actor: &Actor, server: &Server, root_id: &str) -> FileResult<Resolved> {
        if root_id == NODE_ROOT {
            self.require(actor, Action::FileNode, server).await?;
            return Ok(Resolved { id: NODE_ROOT.into(), spec: RootSpec::Node, read_only: false });
        }

        let root = self
            .repo
            .get_root(root_id)
            .await
            .map_err(|e| FileError::Internal(e.to_string()))?
            .filter(|r| r.server_id == server.id)
            .ok_or_else(|| FileError::NotFound(format!("unknown root `{root_id}`")))?;

        // Roots approved before D-083 on an app's folder run as the app now;
        // one around or inside app folders is refused until it is approved again.
        let spec = if Self::os_for(server, &root.spec) == NodeOs::Linux {
            root.spec.for_linux_apps().map_err(FileError::Invalid)?
        } else {
            root.spec
        };

        Ok(Resolved { id: root.id, spec, read_only: root.read_only })
    }

    pub(crate) fn os_for(server: &Server, spec: &RootSpec) -> NodeOs {
        if matches!(spec, RootSpec::Container { .. }) { NodeOs::Linux } else { NodeOs::from_reported(&server.os) }
    }

    /// Authorizes, resolves and checks an operation; returns it bound to its root.
    pub(crate) async fn prepare(
        &self,
        actor: &Actor,
        server: &Server,
        root_id: &str,
        op: FileOp,
    ) -> FileResult<(FileOp, Resolved)> {
        let name = audit_name(&op);
        let actions = actions_for(&op);
        if let Err(e) = self.check_grant(actor, root_id, &actions).await {
            self.denied(actor, name, server, &e.to_string()).await;
            return Err(e);
        }

        for a in actions {
            self.require(actor, a, server).await?;
        }

        let root = self.resolve(actor, server, root_id).await?;
        if root.read_only && op.mutates() {
            self.denied(actor, name, server, "the root is read-only").await;
            return Err(FileError::Denied("this root is read-only".into()));
        }

        let op = op.with_root(root.spec.clone());
        op.validate().map_err(FileError::Invalid)?;
        let os = Self::os_for(server, &root.spec);

        for p in op.paths() {
            if let Some(why) = protected_reason(os, &root.spec.full_path(p)) {
                let reason = format!("protected path ({why})");
                self.denied(actor, name, server, &reason).await;

                return Err(FileError::Denied(reason));
            }
        }

        if let Some(why) = op.read_only_target(os) {
            let reason = format!("read-only system folder ({why}): change it in a terminal");
            self.denied(actor, name, server, &reason).await;

            return Err(FileError::Denied(reason));
        }

        // A moved or removed folder takes everything below it along.
        for p in op.subtrees() {
            if let Some(why) = protected_within(os, &root.spec.full_path(p)) {
                let reason = format!("protected path (it contains protected files: {why})");
                self.denied(actor, name, server, &reason).await;

                return Err(FileError::Denied(reason));
            }
        }

        if let FileOp::TempRead { id, .. } | FileOp::TempDelete { id, .. } = &op
            && !self.owns_archive(actor, server.id, &root.id, id)
        {
            self.denied(actor, name, server, "not the archive's creator or root").await;
            return Err(FileError::NotFound("that archive is gone".into()));
        }

        Ok((op, root))
    }

    pub(crate) async fn call(&self, actor: &Actor, server: &Server, op: &FileOp) -> FileResult<Value> {
        let r = self.transport.call(server.id, &actor.key(), op).await;
        r.map_err(|e| node_error(&e))
    }

    pub(crate) fn details(root: &Resolved, op: &FileOp, out: Option<&Value>) -> Value {
        let mut d = json!({ "root": root.id });

        // An app root (D-083): which app, from our side; the account the
        // node ran it as, as the node reports it.
        if let RootSpec::App { environment, app } = &root.spec {
            d["app"] = json!(format!("{environment}/{app}"));
            if let Some(a) = out.and_then(|o| o.get("as_reported")).and_then(Value::as_str) {
                d["as_reported"] = json!(a.chars().take(64).collect::<String>());
            }
            // Landlock on the node (full, partial, none, error), as reported.
            if let Some(c) = out.and_then(|o| o.get("confined_reported")).and_then(Value::as_str) {
                d["confined_reported"] = json!(c.chars().take(16).collect::<String>());
            }
        }

        match op {
            FileOp::Rename { from, to, .. } | FileOp::Copy { from, to, .. } => {
                d["from"] = json!(from.to_string());
                d["to"] = json!(to.to_string());
            }
            FileOp::TrashRestore { id, .. } => d["trash_id"] = json!(id),
            FileOp::TrashPurge { id, .. } => d["trash_id"] = json!(id),
            FileOp::SetPermissions { path, mode, recursive, dry_run, .. } => {
                d["path"] = json!(path.to_string());
                d["mode"] = json!(format!("{mode:04o}"));
                d["recursive"] = json!(recursive);
                d["dry_run"] = json!(dry_run);
            }
            FileOp::SetOwner { path, owner, group, recursive, dry_run, .. } => {
                d["path"] = json!(path.to_string());
                d["owner"] = json!(owner);
                d["group"] = json!(group);
                d["recursive"] = json!(recursive);
                d["dry_run"] = json!(dry_run);
            }
            FileOp::Compress { sources, dest, format, .. } => {
                d["sources"] = json!(sources.iter().take(50).map(ToString::to_string).collect::<Vec<_>>());
                d["dest"] = json!(dest.as_ref().map(ToString::to_string));
                d["format"] = json!(format);
            }
            FileOp::Extract { archive, dest, replace, .. } => {
                d["archive"] = json!(archive.to_string());
                d["dest"] = json!(dest.to_string());
                d["replace"] = json!(replace);
            }
            FileOp::Search { path, spec, .. } => {
                // Patterns may hold sensitive text: record their shape only.
                d["path"] = json!(path.to_string());
                d["name_pattern"] = json!(!spec.name.is_empty());
                d["content_pattern"] = json!(!spec.content.is_empty());
            }
            _ => d["path"] = json!(op.path().to_string()),
        }

        if let Some(out) = out {
            // Permission changes: counts and the before/after sample.
            for k in ["changed", "unchanged", "skipped", "sample"] {
                if !out[k].is_null() && op.mutates() {
                    d[k] = out[k].clone();
                }
            }

            for k in ["length", "size", "entries", "bytes", "matches", "trash_id", "status", "purged", "offset"] {
                let v = &out[k];
                if !v.is_null() {
                    d[k] = if k == "entries" { json!(v.as_array().map_or(0, Vec::len)) } else { v.clone() };
                }
            }
        }

        d
    }
}
