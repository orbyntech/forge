//! Permissions, owners and ACLs, applied entry by entry.

use forge_core::files::{FilePath, RootSpec, is_forge_internal};
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};
use crate::files::{Fs, Ids, Kind, Meta, Ops, c, protected, with};

/// Changes listed in a permission/owner result (the rest are counted).
const SAMPLE: usize = 50;

/// Describes an entry's current or target state (`"0644"`, `"www-data:www-data"`).
type Describe<'a> = dyn Fn(&Meta) -> String + 'a;
/// Applies a change to one entry.
type Apply<'a> = dyn Fn(&[String], &Meta) -> AgentResult<()> + 'a;

impl<F: Fs> Ops<'_, F> {
    // ---- permissions and owners ----------------------------------------------

    /// Applies `f` to `path` (and below, with `recursive`), skipping links,
    /// protected paths and special files. Returns counts and a sample.
    fn walk_apply(
        &self,
        path: &FilePath,
        recursive: bool,
        dry_run: bool,
        describe: &Describe<'_>,
        target: &Describe<'_>,
        apply: &Apply<'_>,
    ) -> AgentResult<Value> {
        let mut stack = vec![c(path).to_vec()];
        let (mut changed, mut unchanged, mut skipped, mut seen) = (0usize, 0usize, 0usize, 0usize);
        let mut sample = Vec::new();

        while let Some(p) = stack.pop() {
            seen += 1;

            if seen > crate::files::MAX_DELETE_ENTRIES {
                return Err(AgentError::failed("too many entries to change at once"));
            }

            let fp = FilePath::from_components(&p);
            if protected(self.spec, &fp).is_err() {
                skipped += 1;
                continue;
            }

            // The requested path must exist and be reachable (no links);
            // entries that vanish while walking below it are skipped.
            let m = match self.fs.stat(&p) {
                Ok(m) => m,
                Err(e) if p.len() == path.components().len() => return Err(e),
                Err(_) => continue,
            };

            if !matches!(m.kind, Kind::File | Kind::Dir) {
                skipped += 1;
                continue;
            }

            let (before, after) = (describe(&m), target(&m));
            if before == after {
                unchanged += 1;
            } else {
                if !dry_run {
                    apply(&p, &m)?;
                }

                changed += 1;

                if sample.len() < SAMPLE {
                    sample.push(json!({ "path": fp.to_string(), "before": before, "after": after }));
                }
            }

            if recursive && m.kind == Kind::Dir {
                let (names, _, _) = self.fs.read_dir(&p)?;
                stack.extend(names.into_iter().filter(|n| !is_forge_internal(n)).map(|n| with(&p, n)));
            }
        }

        Ok(
            json!({ "path": path.to_string(), "dry_run": dry_run, "changed": changed, "unchanged": unchanged, "skipped": skipped, "sample": sample }),
        )
    }

    pub(crate) fn set_permissions(
        &self,
        path: &FilePath,
        mode: u32,
        recursive: bool,
        dry_run: bool,
    ) -> AgentResult<Value> {
        let describe = |m: &Meta| format!("{:04o}", m.mode.unwrap_or(0) & 0o7777);
        let target = |_: &Meta| format!("{:04o}", mode & 0o7777);
        let apply = |p: &[String], _: &Meta| self.fs.set_mode(p, mode & 0o7777);

        self.walk_apply(path, recursive, dry_run, &describe, &target, &apply)
    }

    pub(crate) fn set_owner(
        &self,
        path: &FilePath,
        owner: Option<&str>,
        group: Option<&str>,
        recursive: bool,
        dry_run: bool,
    ) -> AgentResult<Value> {
        let ids = Ids::get();

        let uid = owner.map(|n| resolve_id(&ids.users, n, "user")).transpose()?;
        let gid = group.map(|n| resolve_id(&ids.groups, n, "group")).transpose()?;

        let name = |id: Option<u32>, map: &std::collections::HashMap<u32, String>| {
            id.map_or_else(|| "?".to_owned(), |i| map.get(&i).cloned().unwrap_or_else(|| i.to_string()))
        };
        let describe = |m: &Meta| format!("{}:{}", name(m.uid, &ids.users), name(m.gid, &ids.groups));
        let target = |m: &Meta| format!("{}:{}", name(uid.or(m.uid), &ids.users), name(gid.or(m.gid), &ids.groups));
        let apply = |p: &[String], _: &Meta| self.fs.set_owner(p, uid, gid);

        self.walk_apply(path, recursive, dry_run, &describe, &target, &apply)
    }

    pub(crate) fn acl(&self, path: &FilePath) -> AgentResult<Value> {
        let m = self.fs.stat(c(path))?;
        let text = self.fs.acl(c(path))?;

        Ok(json!({ "path": path.to_string(), "acl": text, "mode": m.mode.map(|x| format!("{:04o}", x & 0o7777)) }))
    }

    // ---- archives ------------------------------------------------------------
}

/// Root kinds that hold permissions Forge may change.
#[must_use]
pub(crate) fn supports_permissions(spec: &RootSpec) -> bool {
    cfg!(unix) && !matches!(spec, RootSpec::Container { .. })
}

/// Resolves an owner or group by name, or takes a numeric id as is.
/// Container images run as ids with no account on the host (RustFS uses
/// 10001), so a bare number needs no matching entry.
pub(super) fn resolve_id(map: &std::collections::HashMap<u32, String>, n: &str, kind: &str) -> AgentResult<u32> {
    if let Some((id, _)) = map.iter().find(|(_, v)| v.as_str() == n) {
        return Ok(*id);
    }

    n.parse::<u32>().map_err(|_| AgentError::failed(format!("no {kind} `{n}` on this node")))
}
