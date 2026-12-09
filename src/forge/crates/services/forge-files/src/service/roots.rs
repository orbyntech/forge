//! Listing, adding and removing approved roots.

use forge_core::files::{ApprovedRoot, FileOp, FilePath, NODE_ROOT, NodeOs, RootKind, RootSpec, protected_reason};
use forge_core::model::AuditOutcome;
use forge_core::{Action, ServerId};
use serde_json::{Value, json};

use crate::{Actor, FileError, FileResult, FileService, Permissions, RootView, new_root_id};

impl FileService {
    /// The roots the caller may open on a server, with permissions.
    pub async fn roots(&self, actor: &Actor, server_id: ServerId) -> FileResult<(NodeOs, Vec<RootView>)> {
        let server = self.server(server_id).await?;
        self.require(actor, Action::FileRead, &server).await?;
        let perms = Permissions {
            read: true,
            write: self.can(actor, Action::FileWrite, server_id).await,
            delete: self.can(actor, Action::FileDelete, server_id).await,
            admin: self.can(actor, Action::FileAdmin, server_id).await,
        };
        let os = NodeOs::from_reported(&server.os);
        let mut out = Vec::new();

        if self.can(actor, Action::FileNode, server_id).await {
            out.push(RootView {
                id: NODE_ROOT.into(),
                kind: RootKind::Node,
                label: if os == NodeOs::Windows { "Drives".into() } else { "Node filesystem".into() },
                base: "/".into(),
                read_only: false,
                permissions: perms.clone(),
                container: None,
                service_id: None,
            });
        }

        let approved = self.repo.list_roots(server_id).await.map_err(|e| FileError::Internal(e.to_string()))?;

        // Older servers allowed the same folder to be approved twice (F-06).
        // Exact duplicates are shown once (the oldest); the rows stay, so a
        // root id already in use keeps working until an administrator
        // removes it.
        let approved = dedupe_roots(os, approved);

        for r in approved {
            let (base, container) = match &r.spec {
                RootSpec::Node => ("/".to_owned(), None),
                RootSpec::Dir { base } => (base.to_string(), None),
                RootSpec::Container { container, base } => (base.to_string(), Some(container.clone())),
                RootSpec::App { .. } => (r.spec.base().to_string(), None),
            };

            let p = if r.read_only {
                Permissions { read: true, write: false, delete: false, admin: perms.admin }
            } else {
                perms.clone()
            };

            out.push(RootView {
                id: r.id,
                kind: r.kind,
                label: r.label,
                base,
                read_only: r.read_only,
                permissions: p,
                container,
                service_id: r.service_id,
            });
        }

        Ok((os, out))
    }

    /// Approves a directory as a root (`file.admin`, MFA by guardrail).
    #[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
    pub async fn add_root(
        &self,
        actor: &Actor,
        server_id: ServerId,
        kind: RootKind,
        label: String,
        spec: RootSpec,
        read_only: bool,
        service_id: Option<String>,
    ) -> FileResult<ApprovedRoot> {
        let server = self.server(server_id).await?;
        self.require(actor, Action::FileAdmin, &server).await?;
        spec.validate().map_err(FileError::Invalid)?;
        let label = label.trim().to_owned();
        if label.is_empty() || label.len() > 80 {
            return Err(FileError::Invalid("the label must be 1–80 characters".into()));
        }

        let os = Self::os_for(&server, &spec);

        // D-083: on Linux an app's folder becomes an app root (operations
        // run as the app's account); directories around or inside app
        // folders are refused.
        let spec = if os == NodeOs::Linux { spec.for_linux_apps().map_err(FileError::Invalid)? } else { spec };
        let base = match &spec {
            RootSpec::Node => return Err(FileError::Invalid("the whole node is built in".into())),
            RootSpec::Dir { base } => base.clone(),
            RootSpec::Container { base, .. } => {
                if NodeOs::from_reported(&server.os) == NodeOs::Windows {
                    return Err(FileError::Invalid("container roots need a Linux node".into()));
                }

                base.clone()
            }
            RootSpec::App { .. } => {
                if os == NodeOs::Windows {
                    return Err(FileError::Invalid("app roots need a Linux node".into()));
                }

                spec.base()
            }
        };

        let base = &base;

        // One root per node, kind and folder (F-06): a second approval of the
        // same folder is refused and names the root that exists.
        let existing = self.repo.list_roots(server_id).await.map_err(|e| FileError::Internal(e.to_string()))?;
        if let Some(dup) = existing.iter().find(|r| r.kind == kind && same_spec(os, &r.spec, &spec)) {
            return Err(FileError::Conflict(format!(
                "this folder is already a root on this node (`{}`, {}); remove it first to change it",
                dup.id, dup.label
            )));
        }

        if let Some(why) = protected_reason(os, base) {
            return Err(FileError::Denied(format!("protected path ({why}) cannot be a root")));
        }

        // The directory must exist and be a directory (not a link).
        let probe = FileOp::Stat { root: spec.clone(), path: FilePath::root() };
        let out = self.call(actor, &server, &probe).await?;
        if out.pointer("/entry/kind").and_then(Value::as_str) != Some("dir") {
            return Err(FileError::Invalid("the root must be a directory".into()));
        }

        let root = ApprovedRoot {
            id: new_root_id(),
            workspace_id: server.workspace_id,
            server_id,
            kind,
            label,
            spec,
            read_only,
            service_id,
            created_by: actor.key(),
            created_at: self.clock.now(),
        };
        self.repo.put_root(&root).await.map_err(|e| FileError::Internal(e.to_string()))?;
        self.record(
            actor,
            "file.root.create",
            &server,
            AuditOutcome::Success,
            json!({ "root": root.id, "kind": root.kind, "spec": root.spec, "read_only": read_only }),
        )
        .await;

        Ok(root)
    }

    /// Deletes a file root.
    pub async fn delete_root(&self, actor: &Actor, server_id: ServerId, id: &str) -> FileResult<()> {
        let server = self.server(server_id).await?;
        self.require(actor, Action::FileAdmin, &server).await?;
        let root = self
            .repo
            .get_root(id)
            .await
            .map_err(|e| FileError::Internal(e.to_string()))?
            .filter(|r| r.server_id == server_id)
            .ok_or_else(|| FileError::NotFound(format!("unknown root `{id}`")))?;
        self.repo.delete_root(&root.id).await.map_err(|e| FileError::Internal(e.to_string()))?;
        self.record(
            actor,
            forge_core::audit_actions::FILE_ROOT_DELETE,
            &server,
            AuditOutcome::Success,
            json!({ "root": root.id }),
        )
        .await;

        Ok(())
    }
}

/// Whether two root specs cover the same folder (roots approved before
/// D-083 on an app folder count as that app's root).
pub(crate) fn same_spec(os: NodeOs, a: &RootSpec, b: &RootSpec) -> bool {
    let norm = |s: &RootSpec| {
        if os == NodeOs::Linux { s.clone().for_linux_apps().unwrap_or_else(|_| s.clone()) } else { s.clone() }
    };
    norm(a) == norm(b)
}

/// Drops exact duplicates (same kind, folder, service and read-only
/// flag), keeping the oldest of each.
pub(crate) fn dedupe_roots(os: NodeOs, mut roots: Vec<ApprovedRoot>) -> Vec<ApprovedRoot> {
    let mut by_age: Vec<usize> = (0..roots.len()).collect();
    by_age.sort_by_key(|&i| (roots[i].created_at.0, roots[i].id.clone()));
    let mut keep = vec![false; roots.len()];

    for (n, &i) in by_age.iter().enumerate() {
        let r = &roots[i];
        let dup = by_age[..n].iter().any(|&j| {
            let o = &roots[j];
            keep[j]
                && o.kind == r.kind
                && o.service_id == r.service_id
                && o.read_only == r.read_only
                && same_spec(os, &o.spec, &r.spec)
        });
        keep[i] = !dup;
    }

    let mut i = 0;
    roots.retain(|_| {
        i += 1;
        keep[i - 1]
    });

    roots
}
