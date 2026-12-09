//! Deleting into Forge's trash, and listing, restoring and purging it.

use forge_core::files::FilePath;
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

use super::{
    Budget, FilesError, Fs, Kind, MAX_COPY_BYTES, Ops, PathLock, TRASH_BYTES, TRASH_DAYS, TrashMeta, c, copy_tree,
    now_ms, protected, protected_tree, random_id, read_all, remove_tree, tree_size, with, write_small,
};

impl<'a, F: Fs> Ops<'a, F> {
    pub(super) fn delete(&self, path: &FilePath, permanent: bool) -> AgentResult<Value> {
        let m = self.fs.stat(c(path))?;

        if permanent {
            let mut n = 0;
            remove_tree(self.fs, c(path), &mut n)?;

            return Ok(json!({ "path": path.to_string(), "permanent": true, "entries": n }));
        }

        if self.container {
            return Err(AgentError::failed("containers have no trash; delete permanently instead"));
        }

        let trash = self.fs.store("trash")?;
        let id = format!("{}-{}", now_ms(), random_id());
        trash.mkdir(std::slice::from_ref(&id)).map_err(AgentError::from)?;
        let size = tree_size(self.fs, c(path));
        let meta =
            TrashMeta { root: self.spec.clone(), path: path.clone(), deleted_at: now_ms(), size, kind: m.kind.into() };
        let undo = |e: AgentError| {
            let _ = remove_tree(&trash, std::slice::from_ref(&id), &mut 0);
            e
        };
        write_small(&trash, &with(std::slice::from_ref(&id), "meta.json"), &serde_json::to_vec(&meta)?)
            .map_err(undo)?;
        let dest = with(std::slice::from_ref(&id), "item");
        match self.fs.rename(c(path), &trash, &dest, false) {
            Ok(()) => {}
            Err(FilesError::CrossDevice) => {
                if size > MAX_COPY_BYTES {
                    return Err(undo(AgentError::invalid(
                        "too large to move to the trash from this filesystem; delete permanently instead",
                    )));
                }

                let mut budget = Budget::new();
                copy_tree(self.fs, c(path), &trash, &dest, false, &mut budget, &|_, _| Ok(())).map_err(undo)?;
                remove_tree(self.fs, c(path), &mut 0)?;
            }
            Err(e) => return Err(undo(AgentError::from(e))),
        }

        prune_trash(&trash);

        Ok(json!({ "path": path.to_string(), "trash_id": id, "size": size }))
    }

    fn trash_entries(&self, trash: &F) -> Vec<(String, TrashMeta)> {
        let Ok((ids, _, _)) = trash.read_dir(&[]) else { return vec![] };
        ids.into_iter()
            .filter_map(|id| {
                let raw = read_all(trash, &with(std::slice::from_ref(&id), "meta.json"), 64 * 1024).ok()?;
                Some((id, serde_json::from_slice::<TrashMeta>(&raw).ok()?))
            })
            .filter(|(_, m)| &m.root == self.spec)
            .collect()
    }

    pub(super) fn trash_list(&self) -> AgentResult<Value> {
        if self.container {
            return Ok(json!({ "entries": [] }));
        }

        let trash = self.fs.store("trash")?;
        let mut entries = self.trash_entries(&trash);
        entries.sort_by_key(|(_, m)| std::cmp::Reverse(m.deleted_at));
        let entries: Vec<Value> = entries
            .into_iter()
            .map(|(id, m)| json!({ "id": id, "path": m.path.to_string(), "deleted_at": m.deleted_at, "size": m.size, "kind": m.kind }))
            .collect();

        Ok(json!({ "entries": entries }))
    }

    pub(super) fn trash_restore(&self, id: &str, overwrite: bool) -> AgentResult<Value> {
        let trash = self.fs.store("trash")?;
        let (_, meta) = self
            .trash_entries(&trash)
            .into_iter()
            .find(|(i, _)| i == id)
            .ok_or_else(|| AgentError::not_found("that trash entry does not exist for this root"))?;
        protected_tree(self.spec, &meta.path)?;
        let parent = self.fs.stat(c(&meta.path.parent()));
        if parent.ok().map(|m| m.kind) != Some(Kind::Dir) {
            return Err(AgentError::not_found("the original folder no longer exists; recreate it first"));
        }

        let item = with(&[id.to_owned()], "item");
        let _lock = PathLock::take(self.lock_key(&meta.path))?;

        match trash.rename(&item, self.fs, c(&meta.path), overwrite) {
            Ok(()) => {}
            Err(FilesError::CrossDevice) => {
                let mut budget = Budget::new();
                copy_tree(&trash, &item, self.fs, c(&meta.path), overwrite, &mut budget, &|_, t| {
                    protected(self.spec, &FilePath::from_components(t)).map_err(AgentError::from)
                })?;
            }
            Err(FilesError::DestinationExists) => {
                return Err(AgentError::exists("something now exists at the original path"));
            }
            Err(e) => return Err(AgentError::from(e)),
        }

        remove_tree(&trash, &[id.to_owned()], &mut 0)?;

        Ok(json!({ "path": meta.path.to_string(), "restored": true }))
    }

    pub(super) fn trash_purge(&self, id: Option<&str>) -> AgentResult<Value> {
        let trash = self.fs.store("trash")?;
        let mut purged = 0usize;

        for (i, _) in self.trash_entries(&trash) {
            if id.is_none_or(|x| x == i) {
                remove_tree(&trash, &[i], &mut 0)?;
                purged += 1;
            }
        }

        if id.is_some() && purged == 0 {
            return Err(AgentError::not_found("that trash entry does not exist for this root"));
        }

        Ok(json!({ "purged": purged }))
    }
}

/// Drops trash entries past the age limit, then the oldest past the size cap.
fn prune_trash<F: Fs>(trash: &F) {
    let Ok((mut ids, _, _)) = trash.read_dir(&[]) else { return };

    // Ids start with the deletion time: newest first.
    ids.sort_unstable_by(|a, b| b.cmp(a));
    let cutoff = now_ms() - TRASH_DAYS * 86_400_000;
    let mut total = 0u64;

    for id in ids {
        let meta = read_all(trash, &with(std::slice::from_ref(&id), "meta.json"), 64 * 1024)
            .ok()
            .and_then(|r| serde_json::from_slice::<TrashMeta>(&r).ok());
        let (ts, size) = meta.map_or((0, 0), |m| (m.deleted_at, m.size));
        total = total.saturating_add(size);

        if ts < cutoff || total > TRASH_BYTES {
            let _ = remove_tree(trash, &[id], &mut 0);
        }
    }
}
