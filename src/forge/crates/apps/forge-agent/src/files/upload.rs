//! Chunked uploads: partial files and the checked commit.

use base64::Engine as _;
use forge_core::files::{EDITABLE_BYTES, FilePath, Overwrite, UPLOAD_PREFIX};
use serde_json::{Value, json};

use super::{
    CommitError, FileIo, FilesError, FilesResult, Fs, Kind, Meta, OpError, Ops, PathLock, b64, c, sha256_of,
    sweep_stale_parts, with,
};

impl<'a, F: Fs> Ops<'a, F> {
    /// `.forge-upload-<id>.part` next to the destination.
    pub(super) fn partial(path: &FilePath, upload: &str) -> Vec<String> {
        with(c(&path.parent()), format!("{UPLOAD_PREFIX}{upload}.part"))
    }

    pub(super) fn chunk(&self, path: &FilePath, upload: &str, offset: u64, data_b64: &str) -> FilesResult<Value> {
        let data = b64().decode(data_b64).map_err(|_| OpError::BadChunk)?;

        if !matches!(self.fs.stat(c(&path.parent())), Ok(m) if m.kind == Kind::Dir) {
            return Err(self.missing_folder("the destination folder", &path.parent()));
        }

        let tmp = Self::partial(path, upload);

        let f = if offset == 0 {
            sweep_stale_parts(self.fs, c(&path.parent()));
            self.fs.open_write(&tmp, true, true)?
        } else {
            let f = self.fs.open_write(&tmp, false, false).map_err(|_| OpError::UploadGone)?;
            let have = f.meta()?.size;
            if have == offset + data.len() as u64 {
                // A retried chunk that was already written.
                return Ok(json!({ "received": have }));
            }

            if have != offset {
                return Err(OpError::UploadOffset { have, offset }.into());
            }

            f
        };

        if let Err(e) = f.write_all_at(&data, offset) {
            // A half-written chunk (disk full, I/O error) cannot be resumed
            // reliably: drop the partial file so nothing large stays behind.
            drop(f);
            let _ = self.fs.remove_file(&tmp);

            return Err(e.into());
        }

        Ok(json!({ "received": offset + data.len() as u64 }))
    }

    /// Commits an upload. On a refusal that cannot be retried (the target
    /// exists or changed, a failed rename) the partial file is removed, so a
    /// refused upload never leaves a full-size `.part` file behind (F-08).
    /// An incomplete upload or a checksum mismatch keeps it: the client can
    /// resume, or commit again with the right checksum. Abandoned partial
    /// files are swept ([`sweep_stale_parts`]) and removed when the session
    /// expires.
    pub(super) fn commit(
        &self,
        path: &FilePath,
        upload: &str,
        size: u64,
        sha256: &str,
        overwrite: &Overwrite,
    ) -> FilesResult<Value> {
        let _lock = PathLock::take(self.lock_key(path))?;

        match self.commit_locked(path, upload, size, sha256, overwrite) {
            Ok(v) => Ok(v),
            Err(CommitError::Resumable(e)) => Err(e),
            Err(CommitError::Final(e)) => {
                let _ = self.fs.remove_file(&Self::partial(path, upload));

                Err(e)
            }
        }
    }

    fn commit_locked(
        &self,
        path: &FilePath,
        upload: &str,
        size: u64,
        sha256: &str,
        overwrite: &Overwrite,
    ) -> Result<Value, CommitError> {
        let tmp = Self::partial(path, upload);
        let f =
            self.fs.open_write(&tmp, false, false).map_err(|_| CommitError::Resumable(OpError::UploadGone.into()))?;
        let have = f.meta()?.size;
        if have != size {
            return Err(CommitError::Resumable(OpError::UploadIncomplete { have, size }.into()));
        }

        if !sha256_of(&f, size)?.eq_ignore_ascii_case(sha256) {
            return Err(CommitError::Resumable(OpError::ChecksumMismatch.into()));
        }

        f.sync()?;
        let existing = self.fs.stat(c(path)).ok();
        match (&existing, overwrite) {
            (Some(m), _) if m.kind != Kind::File => {
                return Err(CommitError::Final(OpError::ExistsNotAFile { path: path.to_string() }.into()));
            }
            (Some(_), Overwrite::Never) => {
                return Err(CommitError::Final(FilesError::DestinationExists));
            }
            (Some(m), Overwrite::IfVersion { version }) if &m.version != version => {
                return Err(CommitError::Final(OpError::ChangedSinceOpened.into()));
            }
            (None, Overwrite::IfVersion { .. }) => {
                return Err(CommitError::Final(OpError::DeletedSinceOpened.into()));
            }
            _ => {}
        }

        match &existing {
            Some(m) => {
                // New content keeps the owner and permissions but never
                // setuid/setgid: replacing a setuid binary must not hand
                // the new bytes its privileges (re-add with `file.admin`).
                f.chown_like(&Meta { mode: m.mode.map(|x| x & !0o6000), ..m.clone() })?;

                if m.size <= EDITABLE_BYTES && !self.container {
                    // Best effort: a failed revision never blocks a save.
                    let _ = self.save_revision(path);
                }
            }
            None => {
                // The partial file is private (0600) while it uploads; a new
                // file gets the usual 0644 and its folder's owner.
                f.chown_like(&Meta { mode: Some(0o644), ..Meta::default() })?;
                drop(f);
                self.fs.inherit_owner(&tmp)?;
            }
        }

        self.fs.rename(&tmp, self.fs, c(path), existing.is_some()).map_err(|e| match e {
            FilesError::DestinationExists => OpError::CreatedMeanwhile.into(),
            e => e,
        })?;
        let m = self.fs.stat(c(path))?;

        Ok(json!({ "path": path.to_string(), "size": m.size, "version": m.version, "replaced": existing.is_some() }))
    }
}
