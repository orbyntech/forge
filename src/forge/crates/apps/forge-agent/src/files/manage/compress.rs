//! Writing zip and tar archives from a confined tree.

use std::io::Read;

use forge_core::files::{ArchiveFormat, FilePath, UPLOAD_PREFIX, is_forge_internal};
use serde_json::{Value, json};

use crate::files::{FileIo, FilesError, FilesResult, Fs, Kind, Meta, Ops, c, protected, random_id, with};

use super::{Caps, Reader, Writer, copy_into, prune_temp};

/// Adds one directory or file to an archive being written.
type AddEntry<'a, T> = dyn FnMut(&str, &Meta, Option<&T>) -> FilesResult<()> + 'a;

impl<F: Fs> Ops<'_, F> {
    pub(crate) fn compress(
        &self,
        sources: &[FilePath],
        dest: Option<&FilePath>,
        format: ArchiveFormat,
    ) -> FilesResult<Value> {
        if cfg!(windows) && format != ArchiveFormat::Zip {
            return Err(FilesError::ZipOnlyOnWindows);
        }

        let store;

        let (out_fs, tmp, temp_id): (&F, Vec<String>, Option<String>) = match dest {
            Some(d) => {
                if self.fs.stat(c(d)).is_ok() {
                    return Err(FilesError::ArchiveExists);
                }

                (self.fs, with(c(&d.parent()), format!("{UPLOAD_PREFIX}{}.part", random_id())), None)
            }
            None => {
                store = self.fs.store("tmp")?;
                prune_temp(&store);
                let id = format!("{}-{}", random_id(), self.temp_tag());
                (&store, vec![format!("{id}.part")], Some(id))
            }
        };

        let f = out_fs.open_write(&tmp, true, true)?;
        let mut caps = Caps { entries: 0, bytes: 0 };
        let mut skipped: Vec<Value> = Vec::new();
        let result = (|| -> FilesResult<u64> {
            let w = Writer { f: &f, pos: 0, end: 0 };

            match format {
                ArchiveFormat::Zip => {
                    let mut z = zip::ZipWriter::new(w);

                    for s in sources {
                        self.add_tree(s, &mut caps, &mut skipped, &mut |rel, m, f| {
                            let opts = zip::write::SimpleFileOptions::default()
                                .compression_method(zip::CompressionMethod::Deflated)
                                .unix_permissions(if m.kind == Kind::Dir { 0o755 } else { 0o644 });

                            if m.kind == Kind::Dir {
                                z.add_directory(format!("{rel}/"), opts).map_err(FilesError::from)
                            } else {
                                z.start_file(rel, opts)?;
                                copy_into(f, m.size, &mut z)
                            }
                        })?;
                    }

                    let w = z.finish()?;
                    Ok(w.end)
                }
                ArchiveFormat::TarGz | ArchiveFormat::Tar => {
                    let gz = flate2::write::GzEncoder::new(w, flate2::Compression::default());
                    let mut t = tar::Builder::new(gz);

                    for s in sources {
                        self.add_tree(s, &mut caps, &mut skipped, &mut |rel, m, f| {
                            let mut h = tar::Header::new_gnu();
                            h.set_mtime(u64::try_from(m.modified_ms / 1000).unwrap_or(0));

                            if m.kind == Kind::Dir {
                                h.set_entry_type(tar::EntryType::Directory);
                                h.set_mode(0o755);
                                h.set_size(0);
                                h.set_cksum();
                                t.append_data(&mut h, format!("{rel}/"), std::io::empty()).map_err(FilesError::from)
                            } else {
                                h.set_entry_type(tar::EntryType::Regular);
                                h.set_mode(0o644);
                                h.set_size(m.size);
                                h.set_cksum();
                                let file = f.ok_or(FilesError::MissingFile)?;
                                let r = Reader { f: file, pos: 0, len: m.size };
                                t.append_data(&mut h, rel, r.take(m.size)).map_err(FilesError::from)
                            }
                        })?;
                    }

                    let gz = t.into_inner()?;
                    let w = gz.finish()?;
                    Ok(w.end)
                }
            }
        })();

        let size = match result {
            Ok(n) => n,
            Err(e) => {
                let _ = out_fs.remove_file(&tmp);
                return Err(e);
            }
        };

        f.sync()?;

        if dest.is_some() {
            // Written private (0600) while it fills; a finished archive in a
            // folder gets the usual 0644 like any new file (download-only
            // temporary archives stay private).
            f.chown_like(&Meta { mode: Some(0o644), ..Meta::default() })?;
        }

        drop(f);

        match (dest, temp_id) {
            (Some(d), _) => {
                out_fs.inherit_owner(&tmp)?;
                out_fs.rename(&tmp, out_fs, c(d), false)?;
                Ok(
                    json!({ "dest": d.to_string(), "size": size, "entries": caps.entries, "bytes": caps.bytes, "skipped": skipped }),
                )
            }
            (None, Some(id)) => {
                let ext = if format == ArchiveFormat::Zip { "zip" } else { "tar.gz" };
                out_fs.rename(&tmp, out_fs, &[format!("{id}.{ext}")], false)?;
                Ok(
                    json!({ "temp_id": id, "ext": ext, "size": size, "entries": caps.entries, "bytes": caps.bytes, "skipped": skipped }),
                )
            }
            (None, None) => Err(FilesError::NoDestination),
        }
    }

    /// Walks `src` (file or tree), naming entries relative to its parent,
    /// and calls `add` for each directory and regular file.
    fn add_tree(
        &self,
        src: &FilePath,
        caps: &mut Caps,
        skipped: &mut Vec<Value>,
        add: &mut AddEntry<'_, F::File>,
    ) -> FilesResult<()> {
        let parent_len = src.components().len().saturating_sub(1);
        let mut stack = vec![c(src).to_vec()];

        while let Some(p) = stack.pop() {
            let fp = FilePath::from_components(&p);
            let rel = p[parent_len..].join("/");

            if protected(self.spec, &fp).is_err() {
                skipped.push(json!({ "path": fp.to_string(), "reason": "protected" }));
                continue;
            }

            let m = self.fs.stat(&p)?;
            match m.kind {
                Kind::Dir => {
                    caps.entry()?;
                    add(&rel, &m, None)?;
                    let (mut names, _, _) = self.fs.read_dir(&p)?;
                    names.sort_unstable_by(|a, b| b.cmp(a));
                    stack.extend(names.into_iter().filter(|n| !is_forge_internal(n)).map(|n| with(&p, n)));
                }
                Kind::File => {
                    caps.entry()?;
                    caps.bytes(m.size, u64::MAX)?;
                    let (f, m) = self.open_regular(&p)?;
                    add(&rel, &m, Some(&f))?;
                }
                Kind::Symlink | Kind::Other => {
                    skipped.push(json!({ "path": fp.to_string(), "reason": if m.kind == Kind::Symlink { "link" } else { "special file" } }));
                }
            }
        }

        Ok(())
    }
}
