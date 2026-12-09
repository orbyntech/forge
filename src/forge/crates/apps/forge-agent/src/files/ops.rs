//! [`Ops`]: dispatch of one operation, listing, opening, folders and renames.

use base64::Engine as _;
use forge_core::files::{EntryKind, FileEntry, FileOp, FilePath, NodeOs, RootSpec, is_forge_internal};
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

use super::{
    Budget, FileIo, FilesError, Fs, Kind, Meta, OS, PathLock, b64, c, copy_tree, entry, manage, not_a_folder,
    protected, protected_tree, read_range, remove_tree, search, sha256_of, with,
};

/// Operations over one opened root.
pub(crate) struct Ops<'a, F: Fs> {
    pub(super) fs: &'a F,
    pub(super) spec: &'a RootSpec,
    /// Container roots have no trash or revisions.
    pub(super) container: bool,
}

impl<'a, F: Fs> Ops<'a, F> {
    pub(crate) fn new(fs: &'a F, spec: &'a RootSpec, container: bool) -> Self {
        Self { fs, spec, container }
    }

    pub(crate) fn run(&self, op: &FileOp) -> AgentResult<Value> {
        for p in op.paths() {
            protected(self.spec, p)?;
        }

        for p in op.subtrees() {
            protected_tree(self.spec, p)?;
        }

        match op {
            FileOp::List { path, offset, limit, hidden, .. } => self.list(path, *offset, *limit, *hidden),
            FileOp::Stat { path, .. } => {
                let m = self.fs.stat(c(path))?;
                Ok(
                    json!({ "path": path.to_string(), "entry": entry(path.name().unwrap_or("/"), &m), "version": m.version }),
                )
            }
            FileOp::Read { path, offset, length, version, .. } => {
                let (f, m) = self.open_regular(c(path))?;
                if version.as_ref().is_some_and(|x| *x != m.version) {
                    return Err(AgentError::failed("source changed: the file was modified or replaced"));
                }

                let data = read_range(&f, *offset, m.size.saturating_sub(*offset).min(u64::from(*length)))?;
                Ok(json!({
                    "path": path.to_string(),
                    "offset": offset,
                    "length": data.len(),
                    "size": m.size,
                    "eof": offset + data.len() as u64 >= m.size,
                    "version": m.version,
                    "modified_ms": m.modified_ms,
                    "content_b64": b64().encode(&data),
                }))
            }
            FileOp::Hash { path, .. } => {
                let (f, m) = self.open_regular(c(path))?;
                let hash = sha256_of(&f, m.size)?;
                Ok(json!({ "path": path.to_string(), "sha256": hash, "size": m.size, "version": m.version }))
            }
            FileOp::Mkdir { path, parents, .. } => self.mkdir(path, *parents),
            FileOp::UploadChunk { path, upload, offset, data_b64, .. } => self.chunk(path, upload, *offset, data_b64),
            FileOp::UploadStatus { path, upload, .. } => {
                let received = self.fs.stat(&Self::partial(path, upload)).map(|m| m.size).unwrap_or(0);
                Ok(json!({ "received": received }))
            }
            FileOp::UploadCommit { path, upload, size, sha256, overwrite, .. } => {
                self.commit(path, upload, *size, sha256, overwrite)
            }
            FileOp::UploadAbort { path, upload, .. } => {
                let _ = self.fs.remove_file(&Self::partial(path, upload));
                Ok(json!({ "aborted": true }))
            }
            FileOp::Rename { from, to, overwrite, .. } => self.rename(from, to, *overwrite),
            FileOp::Copy { from, to, overwrite, .. } => {
                let _lock = PathLock::take(self.lock_key(to))?;
                let mut budget = Budget::new();
                copy_tree(self.fs, c(from), self.fs, c(to), *overwrite, &mut budget, &|f, t| self.check_pair(f, t))?;
                Ok(
                    json!({ "from": from.to_string(), "to": to.to_string(), "bytes": budget.bytes, "entries": budget.entries }),
                )
            }
            FileOp::Delete { path, permanent, .. } => self.delete(path, *permanent),
            FileOp::TrashList { .. } => self.trash_list(),
            FileOp::TrashRestore { id, overwrite, .. } => self.trash_restore(id, *overwrite),
            FileOp::TrashPurge { id, .. } => self.trash_purge(id.as_deref()),
            FileOp::Revisions { path, .. } => self.revisions(path),
            FileOp::RevisionRead { path, revision, offset, length, .. } => {
                self.revision_read(path, revision, *offset, *length)
            }
            FileOp::Search { path, spec, .. } => search::run(self.fs, self.spec, path, spec),
            FileOp::SetPermissions { path, mode, recursive, dry_run, .. } => {
                if !manage::supports_permissions(self.spec) {
                    return Err(AgentError::failed(
                        "permissions can be changed on Linux node and directory roots only",
                    ));
                }

                self.set_permissions(path, *mode, *recursive, *dry_run).map_err(AgentError::from)
            }
            FileOp::SetOwner { path, owner, group, recursive, dry_run, .. } => {
                if !manage::supports_permissions(self.spec) {
                    return Err(AgentError::failed("owners can be changed on Linux node and directory roots only"));
                }

                self.set_owner(path, owner.as_deref(), group.as_deref(), *recursive, *dry_run).map_err(AgentError::from)
            }
            FileOp::Acl { path, .. } => self.acl(path).map_err(AgentError::from),
            FileOp::Compress { sources, dest, format, .. } => {
                self.compress(sources, dest.as_ref(), *format).map_err(AgentError::from)
            }
            FileOp::Extract { archive, dest, replace, .. } => {
                self.extract(archive, dest, *replace).map_err(AgentError::from)
            }
            FileOp::TempRead { id, offset, length, .. } => {
                self.temp_read(id, *offset, *length).map_err(AgentError::from)
            }
            FileOp::TempDelete { id, .. } => self.temp_delete(id).map_err(AgentError::from),
        }
    }

    pub(super) fn lock_key(&self, path: &FilePath) -> String {
        format!("{}\n{path}", serde_json::to_string(self.spec).unwrap_or_default())
    }

    fn check_pair(&self, from: &[String], to: &[String]) -> AgentResult<()> {
        protected(self.spec, &FilePath::from_components(from))?;
        protected(self.spec, &FilePath::from_components(to)).map_err(AgentError::from)
    }

    fn list(&self, path: &FilePath, offset: u32, limit: u32, hidden: bool) -> AgentResult<Value> {
        let dir = self.fs.stat(c(path))?;
        if dir.kind == Kind::Symlink {
            return Err(AgentError::failed(format!("`{path}` is a link; Forge does not follow links")));
        }

        if dir.kind != Kind::Dir {
            return Err(AgentError::failed(format!("`{path}` is not a directory")));
        }

        let (names, skipped, truncated) = self.fs.read_dir(c(path))?;
        let mut items: Vec<(String, Meta)> = names
            .into_iter()
            .filter(|n| !is_forge_internal(n) && (hidden || !n.starts_with('.')))
            // An entry removed since the listing is skipped.
            .filter_map(|n| self.fs.stat(&with(c(path), n.clone())).ok().map(|m| (n, m)))
            .filter(|(_, m)| hidden || !m.hidden)
            .collect();
        items.sort_by(|a, b| {
            if OS == NodeOs::Windows {
                a.0.to_lowercase().cmp(&b.0.to_lowercase()).then_with(|| a.0.cmp(&b.0))
            } else {
                a.0.cmp(&b.0)
            }
        });
        let total = items.len();
        let entries: Vec<FileEntry> = items
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(|(n, m)| {
                let mut e = entry(&n, &m);
                e.mount = m.kind == Kind::Dir && dir.dev != 0 && m.dev != dir.dev;
                e.protected = path.join(&n).map_or(true, |p| protected(self.spec, &p).is_err());
                e
            })
            .collect();

        Ok(json!({
            "path": path.to_string(),
            "offset": offset,
            "total": total,
            "truncated": truncated,
            "skipped_names": skipped,
            "entries": entries,
        }))
    }

    /// Opens a regular file, refusing hard links to protected files.
    pub(crate) fn open_regular(&self, path: &[String]) -> AgentResult<(F::File, Meta)> {
        let f = self.fs.open_read(path)?;
        let m = f.meta()?;
        if m.kind != Kind::File {
            return Err(AgentError::failed(format!(
                "`{}` is not a regular file",
                path.last().map_or("/", String::as_str)
            )));
        }

        if m.nlink > 1 && self.fs.is_protected_inode(m.dev, m.ino) {
            return Err(AgentError::denied("protected path (hard link to a protected file)"));
        }

        Ok((f, m))
    }

    /// The first folder on the way to `dir` (itself included) that is
    /// missing or not a folder, for errors that name the whole path.
    pub(crate) fn first_missing(&self, dir: &FilePath) -> Option<FilePath> {
        let comps = c(dir);
        (1..=comps.len()).map(|i| &comps[..i]).find_map(|sub| match self.fs.stat(sub) {
            Ok(m) if m.kind == Kind::Dir => None,
            _ => Some(FilePath::from_components(sub)),
        })
    }

    /// The error for a folder that is missing below `dir`.
    pub(crate) fn missing_folder(&self, what: &str, dir: &FilePath) -> AgentError {
        match self.first_missing(dir) {
            Some(m) if self.fs.stat(c(&m)).is_ok() => not_a_folder(&m).into(),
            Some(m) if &m == dir => AgentError::not_found(format!("{what} {dir} does not exist")),
            Some(m) => AgentError::not_found(format!("{what} {dir} does not exist (its parent folder {m} is missing)")),
            None => AgentError::not_found(format!("{what} {dir} is not available")),
        }
    }

    /// Creates `path`; with `parents`, every missing folder on the way.
    pub(super) fn mkdir(&self, path: &FilePath, parents: bool) -> AgentResult<Value> {
        if !parents {
            if let Some(m) = self.first_missing(&path.parent()) {
                return Err(if self.fs.stat(c(&m)).is_ok() {
                    not_a_folder(&m).into()
                } else {
                    AgentError::not_found(format!("parent folder {m} does not exist; create it first or use `parents`"))
                });
            }

            match self.fs.mkdir(c(path)) {
                Ok(()) => {}
                Err(FilesError::DestinationExists) => {
                    return Err(AgentError::exists(format!("`{path}` already exists")));
                }
                Err(e) => return Err(AgentError::from(e)),
            }

            self.fs.inherit_owner(c(path))?;

            return Ok(json!({ "path": path.to_string(), "created": 1 }));
        }

        let comps = c(path);
        let mut created = 0u32;

        for i in 1..=comps.len() {
            let sub = &comps[..i];
            let shown = FilePath::from_components(sub);
            protected(self.spec, &shown)?;

            match self.fs.mkdir(sub) {
                Ok(()) => {
                    self.fs.inherit_owner(sub)?;
                    created += 1;
                }
                Err(FilesError::DestinationExists) => {
                    if self.fs.stat(sub)?.kind != Kind::Dir {
                        return Err(not_a_folder(&shown).into());
                    }
                }
                Err(e) => return Err(AgentError::from(e)),
            }
        }

        Ok(json!({ "path": path.to_string(), "created": created }))
    }

    pub(super) fn rename(&self, from: &FilePath, to: &FilePath, overwrite: bool) -> AgentResult<Value> {
        let _lock = PathLock::take(self.lock_key(to))?;
        let src = self.fs.stat(c(from))?;

        match self.fs.rename(c(from), self.fs, c(to), overwrite) {
            Ok(()) => {}
            Err(FilesError::CrossDevice) => {
                let mut budget = Budget::new();
                copy_tree(self.fs, c(from), self.fs, c(to), overwrite, &mut budget, &|f, t| self.check_pair(f, t))?;
                remove_tree(self.fs, c(from), &mut 0)?;
            }
            Err(e) => return Err(AgentError::from(e)),
        }

        Ok(json!({ "from": from.to_string(), "to": to.to_string(), "kind": EntryKind::from(src.kind) }))
    }
}
