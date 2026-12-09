//! Extracting an archive into a hidden folder that is swapped into place.

use std::io::Read;

use forge_core::files::{ARCHIVE_MAX_ENTRIES, ARCHIVE_MAX_RATIO, ArchiveFormat, FilePath, UPLOAD_PREFIX};
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};
use crate::files::{FileIo, Fs, FsError, Kind, Meta, Ops, c, protected, random_id, remove_tree, with};

use super::{Caps, Reader, safe_entry};

impl<F: Fs> Ops<'_, F> {
    /// Unpacks `archive` into a hidden folder next to `dest`, then moves it
    /// into place. With `replace`, an existing folder `dest` is swapped for
    /// it: atomically on Linux (`RENAME_EXCHANGE`), so a site served from
    /// `dest` never answers 404; elsewhere with two quick renames. The old
    /// content is removed afterwards.
    pub(crate) fn extract(&self, archive: &FilePath, dest: &FilePath, replace: bool) -> AgentResult<Value> {
        let format = ArchiveFormat::from_name(archive.name().unwrap_or_default())
            .ok_or_else(|| AgentError::failed("unknown archive type"))?;
        let existing = self.fs.stat(c(dest)).ok();
        match &existing {
            Some(_) if !replace => {
                return Err(AgentError::exists("the destination already exists; choose a new folder or use `replace`"));
            }
            Some(m) if m.kind != Kind::Dir => {
                return Err(AgentError::failed(format!("`{dest}` exists and is not a folder")));
            }
            _ => {}
        }

        let parent = c(&dest.parent()).to_vec();
        if self.fs.stat(&parent).ok().map(|m| m.kind) != Some(Kind::Dir) {
            return Err(self.missing_folder("the destination's folder", &dest.parent()));
        }

        let (src, am) = self.open_regular(c(archive))?;
        let tmp = with(&parent, format!("{UPLOAD_PREFIX}{}.part", random_id()));
        self.fs.mkdir(&tmp).map_err(FsError::into_error)?;
        let mut caps = Caps { entries: 0, bytes: 0 };
        let mut skipped: Vec<Value> = Vec::new();
        let r = self.extract_into(format, &src, am.size, &tmp, dest, &mut caps, &mut skipped);
        if let Err(e) = r {
            let _ = remove_tree(self.fs, &tmp, &mut 0);
            return Err(e);
        }

        if existing.is_some() {
            // The new folder gets its parent folder's owner before it goes live.
            if let Err(e) = self.fs.inherit_owner(&tmp) {
                let _ = remove_tree(self.fs, &tmp, &mut 0);
                return Err(e);
            }

            let old = self.swap_in(&tmp, c(dest), &parent).inspect_err(|_| {
                let _ = remove_tree(self.fs, &tmp, &mut 0);
            })?;

            // Best effort: the new content is live; leftovers are hidden
            // (`.forge-upload-…`) and never listed.
            let _ = remove_tree(self.fs, &old, &mut 0);
        } else {
            if let Err(e) = self.fs.rename(&tmp, self.fs, c(dest), false) {
                let _ = remove_tree(self.fs, &tmp, &mut 0);
                return Err(e.into_error());
            }

            self.fs.inherit_owner(c(dest))?;
        }

        Ok(json!({
            "dest": dest.to_string(),
            "entries": caps.entries,
            "bytes": caps.bytes,
            "skipped": skipped,
            "replaced": existing.is_some(),
        }))
    }

    /// Puts the folder `tmp` at `dest` and returns where the old `dest` now
    /// is (a hidden sibling, to be removed).
    fn swap_in(&self, tmp: &[String], dest: &[String], parent: &[String]) -> AgentResult<Vec<String>> {
        if self.fs.exchange(tmp, dest)? {
            // `tmp` now holds the old content.
            return Ok(tmp.to_vec());
        }

        let old = with(parent, format!("{UPLOAD_PREFIX}{}.old", random_id()));
        self.fs.rename(dest, self.fs, &old, false).map_err(FsError::into_error)?;

        if let Err(e) = self.fs.rename(tmp, self.fs, dest, false) {
            // Put the old content back.
            let _ = self.fs.rename(&old, self.fs, dest, false);
            return Err(e.into_error());
        }

        Ok(old)
    }

    #[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
    fn extract_into(
        &self,
        format: ArchiveFormat,
        src: &F::File,
        size: u64,
        tmp: &[String],
        dest: &FilePath,
        caps: &mut Caps,
        skipped: &mut Vec<Value>,
    ) -> AgentResult<()> {
        let reader = Reader { f: src, pos: 0, len: size };

        match format {
            ArchiveFormat::Zip => {
                let mut z = zip::ZipArchive::new(reader)
                    .map_err(|e| AgentError::failed(format!("not a valid zip archive: {e}")))?;

                if z.len() > ARCHIVE_MAX_ENTRIES {
                    return Err(AgentError::failed(format!("the archive has more than {ARCHIVE_MAX_ENTRIES} entries")));
                }

                let declared: u64 = (0..z.len()).filter_map(|i| z.by_index_raw(i).ok().map(|e| e.size())).sum();

                if let Some(free) = self.fs.free_bytes(tmp)
                    && free < declared
                {
                    return Err(AgentError::failed("not enough free space to extract"));
                }

                for i in 0..z.len() {
                    let mut e = z.by_index(i).map_err(|e| AgentError::failed(format!("damaged zip archive: {e}")))?;
                    let name =
                        e.name().map_err(|err| AgentError::failed(format!("damaged zip archive: {err}")))?.into_owned();
                    let comps = safe_entry(&name)?;
                    caps.entry()?;

                    if comps.is_empty() {
                        continue;
                    }

                    let mode = e.unix_mode().unwrap_or(0);
                    let kind = mode & 0o170_000;

                    if e.is_dir() {
                        self.mkdirs(tmp, &comps, dest)?;
                    } else if kind == 0o120_000 || (kind != 0 && kind != 0o100_000) {
                        skipped.push(
                            json!({ "entry": name, "reason": if kind == 0o120_000 { "link" } else { "special file" } }),
                        );
                    } else {
                        if e.size() > 1024 * 1024 && e.size() > e.compressed_size().saturating_mul(ARCHIVE_MAX_RATIO) {
                            return Err(AgentError::failed(format!(
                                "entry `{name}` expands more than 200 times (possible zip bomb)"
                            )));
                        }

                        self.write_entry(tmp, &comps, dest, &mut e, size, caps)?;
                    }
                }

                Ok(())
            }
            ArchiveFormat::TarGz | ArchiveFormat::Tar => {
                let inner: Box<dyn Read + '_> = if format == ArchiveFormat::Tar {
                    Box::new(reader)
                } else {
                    Box::new(flate2::read::GzDecoder::new(reader))
                };

                let mut t = tar::Archive::new(inner);

                for entry in t.entries().map_err(|e| AgentError::failed(format!("not a valid tar archive: {e}")))? {
                    let mut e = entry.map_err(|e| AgentError::failed(format!("damaged tar archive: {e}")))?;
                    let name = String::from_utf8_lossy(&e.path_bytes()).into_owned();
                    let comps = safe_entry(&name)?;
                    caps.entry()?;

                    if comps.is_empty() {
                        continue;
                    }

                    match e.header().entry_type() {
                        tar::EntryType::Directory => self.mkdirs(tmp, &comps, dest)?,
                        tar::EntryType::Regular | tar::EntryType::Continuous => {
                            self.write_entry(tmp, &comps, dest, &mut e, size, caps)?;
                        }
                        // Long-name and PAX headers are handled by the reader itself.
                        tar::EntryType::XGlobalHeader
                        | tar::EntryType::XHeader
                        | tar::EntryType::GNULongName
                        | tar::EntryType::GNULongLink => {}
                        tar::EntryType::Symlink | tar::EntryType::Link => {
                            skipped.push(json!({ "entry": name, "reason": "link" }));
                        }
                        _ => skipped.push(json!({ "entry": name, "reason": "special file" })),
                    }
                }

                Ok(())
            }
        }
    }

    /// Creates the folders of `comps` inside `tmp` (no links followed).
    fn mkdirs(&self, tmp: &[String], comps: &[String], dest: &FilePath) -> AgentResult<()> {
        let mut p = tmp.to_vec();

        for (i, comp) in comps.iter().enumerate() {
            p.push(comp.clone());
            protected(self.spec, &dest.append(&FilePath::from_components(&comps[..=i])))?;

            match self.fs.mkdir(&p) {
                Ok(()) | Err(FsError::Exists) => {}
                Err(e) => return Err(e.into_error()),
            }

            if self.fs.stat(&p)?.kind != Kind::Dir {
                return Err(AgentError::failed(format!(
                    "archive entry `{}` collides with a file",
                    comps[..=i].join("/")
                )));
            }
        }

        Ok(())
    }

    fn write_entry(
        &self,
        tmp: &[String],
        comps: &[String],
        dest: &FilePath,
        r: &mut dyn Read,
        archive_size: u64,
        caps: &mut Caps,
    ) -> AgentResult<()> {
        let (name, parents) = comps.split_last().ok_or_else(|| AgentError::failed("empty entry"))?;
        self.mkdirs(tmp, parents, dest)?;
        protected(self.spec, &dest.append(&FilePath::from_components(comps)))?;
        let mut p = tmp.to_vec();
        p.extend(comps.iter().cloned());

        if self.fs.stat(&p).is_ok() {
            return Err(AgentError::exists(format!("archive entry `{}` appears twice", comps.join("/"))));
        }

        let f = self.fs.open_write(&p, true, true)?;
        f.chown_like(&Meta { mode: Some(0o644), ..Meta::default() })?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut off = 0u64;

        loop {
            let n = r.read(&mut buf).map_err(|e| AgentError::failed(format!("damaged archive entry `{name}`: {e}")))?;
            if n == 0 {
                break;
            }

            caps.bytes(n as u64, archive_size)?;
            f.write_all_at(&buf[..n], off)?;
            off += n as u64;
        }

        Ok(())
    }
}
