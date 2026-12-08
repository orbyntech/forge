//! The SFTP request handler: each request mapped to a file-service operation.

use std::collections::HashMap;
use std::time::Instant;

use forge_core::files::{FileEntry, FileOp, MAX_READ_BYTES, Overwrite, RootKind, RootSpec};
use forge_files::Audit;
use russh_sftp::protocol::{Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Status, StatusCode, Version};
use serde_json::{Value, json};

use super::error::{SftpError, err};
use super::paths::{attrs, dir_attrs, normalize};
use super::session::{Open, SftpSession, Upload, slice_ahead};

/// Directory entries fetched per listing page.
const PAGE: u32 = 1000;
/// Directory entries shown at most.
const MAX_ENTRIES: usize = 20_000;

impl russh_sftp::server::Handler for SftpSession {
    type Error = SftpError;

    fn unimplemented(&self) -> Self::Error {
        err(StatusCode::OpUnsupported, "not supported")
    }

    async fn init(&mut self, _version: u32, _ext: HashMap<String, String>) -> Result<Version, Self::Error> {
        Ok(Version::new())
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, Self::Error> {
        let p = normalize(&path);
        Ok(Name { id, files: vec![File::new(p, dir_attrs())] })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        Ok(Attrs { id, attrs: SftpSession::stat(self, &path).await? })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        Ok(Attrs { id, attrs: SftpSession::stat(self, &path).await? })
    }

    async fn fstat(&mut self, id: u32, handle: String) -> Result<Attrs, Self::Error> {
        let attrs = match self.handles.get(&handle) {
            Some(Open::Read { size, .. }) => {
                FileAttributes { size: Some(*size), permissions: Some(0o100_644), ..FileAttributes::empty() }
            }
            Some(Open::Write(up)) => {
                FileAttributes { size: Some(up.next), permissions: Some(0o100_644), ..FileAttributes::empty() }
            }
            Some(Open::Dir { .. }) => dir_attrs(),
            None => return Err(err(StatusCode::Failure, "invalid handle")),
        };

        Ok(Attrs { id, attrs })
    }

    async fn setstat(&mut self, id: u32, _path: String, _attrs: FileAttributes) -> Result<Status, Self::Error> {
        // Times and permissions are not changed through SFTP; accept so
        // clients that set them after an upload do not fail the transfer.
        Ok(ok(id))
    }

    async fn fsetstat(&mut self, id: u32, _handle: String, _attrs: FileAttributes) -> Result<Status, Self::Error> {
        Ok(ok(id))
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, Self::Error> {
        let norm = normalize(&path);
        if let Some((_, p, _)) = self.locate(&norm)?
            && !p.is_root()
        {
            let a = SftpSession::stat(self, &norm).await?;
            if !a.is_dir() {
                return Err(err(StatusCode::Failure, "not a directory"));
            }
        }

        let handle = self.handle(Open::Dir { listed: false, path: norm });

        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: String) -> Result<Name, Self::Error> {
        let path = match self.handles.get_mut(&handle) {
            Some(Open::Dir { listed, path }) => {
                if *listed {
                    return Err(err(StatusCode::Eof, ""));
                }

                *listed = true;
                path.clone()
            }
            _ => return Err(err(StatusCode::Failure, "invalid handle")),
        };

        let Some((root, p, _)) = self.locate(&path)? else {
            let files = self.roots.iter().map(|r| File::new(r.name.clone(), dir_attrs())).collect();
            return Ok(Name { id, files });
        };

        let mut files = Vec::new();
        let mut offset = 0u32;

        loop {
            let op = FileOp::List { root: RootSpec::Node, path: p.clone(), offset, limit: PAGE, hidden: true };
            let out = self.run(&root, op).await?;
            let entries: Vec<FileEntry> = serde_json::from_value(out["entries"].clone()).unwrap_or_default();
            let n = entries.len();
            files.extend(entries.iter().filter(|e| !e.protected).map(|e| File::new(e.name.clone(), attrs(e))));
            offset += u32::try_from(n).unwrap_or(PAGE);

            if n == 0 || u64::from(offset) >= out["total"].as_u64().unwrap_or(0) || files.len() >= MAX_ENTRIES {
                break;
            }
        }

        self.audit(
            forge_core::audit_actions::FILE_LIST,
            json!({ "root": root, "path": p.to_string(), "entries": files.len(), "via": "sftp" }),
        )
        .await;

        Ok(Name { id, files })
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        pflags: OpenFlags,
        _attrs: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let (root, path, _) = self.locate(&filename)?.ok_or_else(|| err(StatusCode::Failure, "not a file"))?;
        if path.is_root() {
            return Err(err(StatusCode::Failure, "not a file"));
        }

        let writing = pflags.intersects(OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::APPEND);
        if !writing {
            let out = self.run(&root, FileOp::Stat { root: RootSpec::Node, path: path.clone() }).await?;
            if out.pointer("/entry/kind").and_then(Value::as_str) != Some("file") {
                return Err(err(StatusCode::Failure, "not a regular file"));
            }

            let size = out.pointer("/entry/size").and_then(Value::as_u64).unwrap_or(0);
            let version = out["version"].as_str().unwrap_or_default().to_owned();
            let handle =
                self.handle(Open::Read { root, path, size, version, sent: 0, started: Instant::now(), ahead: None });

            return Ok(Handle { id, handle });
        }

        if !self.write {
            return Err(err(StatusCode::PermissionDenied, "this access is read-only"));
        }

        if pflags.contains(OpenFlags::APPEND) {
            return Err(err(StatusCode::OpUnsupported, "appending is not supported; upload the whole file"));
        }

        // Replacing an existing file needs the delete permission too.
        let overwrite =
            if pflags.contains(OpenFlags::EXCLUDE) || !self.delete { Overwrite::Never } else { Overwrite::Always };
        let up = self
            .files
            .begin_upload(&self.actor, self.server, &root, path.clone(), forge_files::MAX_UPLOAD_BYTES, overwrite)
            .await?;
        let handle = self.handle(Open::Write(Box::new(Upload {
            root,
            path,
            id: up.id,
            buf: Vec::new(),
            next: 0,
            sent: 0,
            hash: ring::digest::Context::new(&ring::digest::SHA256),
        })));

        Ok(Handle { id, handle })
    }

    async fn read(&mut self, id: u32, handle: String, offset: u64, len: u32) -> Result<Data, Self::Error> {
        let Some(Open::Read { root, path, size, version, ahead, .. }) = self.handles.get(&handle) else {
            return Err(err(StatusCode::Failure, "invalid handle"));
        };

        if offset >= *size {
            return Err(err(StatusCode::Eof, ""));
        }

        let want = usize::try_from(len.clamp(1, MAX_READ_BYTES)).unwrap_or(32 * 1024);
        let data = match ahead.as_ref().and_then(|(at, buf)| slice_ahead(*at, buf, offset, want)) {
            Some(d) => d,
            None => {
                let (root, path, version) = (root.clone(), path.clone(), version.clone());
                let fetched = self.read_ahead(&root, &path, &version, offset).await?;
                let served = fetched[..fetched.len().min(want)].to_vec();

                if let Some(Open::Read { ahead, .. }) = self.handles.get_mut(&handle) {
                    *ahead = Some((offset, fetched));
                }

                served
            }
        };

        let Some(Open::Read { started, sent, .. }) = self.handles.get(&handle) else {
            return Err(err(StatusCode::Failure, "invalid handle"));
        };

        let (started, total) = (*started, *sent);

        if data.is_empty() {
            return Err(err(StatusCode::Eof, ""));
        }

        let n = data.len() as u64;

        if let Some(Open::Read { sent, .. }) = self.handles.get_mut(&handle) {
            *sent += n;
        }

        self.pace(started, total + n).await;
        self.record_usage(n, false).await;

        Ok(Data { id, data })
    }

    async fn write(&mut self, id: u32, handle: String, offset: u64, data: Vec<u8>) -> Result<Status, Self::Error> {
        let Some(Open::Write(mut up)) = self.handles.remove(&handle) else {
            return Err(err(StatusCode::Failure, "invalid handle"));
        };

        if offset != up.next {
            self.handles.insert(handle, Open::Write(up));
            return Err(err(StatusCode::Failure, "only sequential writes are supported"));
        }

        up.hash.update(&data);
        up.next += data.len() as u64;
        up.buf.extend_from_slice(&data);
        let r = self.flush(&mut up, false).await;
        let n = data.len() as u64;
        self.handles.insert(handle, Open::Write(up));
        r?;
        self.record_usage(n, false).await;

        Ok(ok(id))
    }

    async fn close(&mut self, id: u32, handle: String) -> Result<Status, Self::Error> {
        match self.handles.remove(&handle) {
            Some(Open::Write(mut up)) => {
                let result = async {
                    self.flush(&mut up, true).await?;
                    let sha: String = up.hash.clone().finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
                    self.files.commit_upload_sized(&self.actor, &up.id, Some(up.next), &sha).await?;
                    Ok::<(), SftpError>(())
                }
                .await;

                if result.is_err() {
                    let _ = self.files.abort_upload(&self.actor, &up.id).await;
                }

                self.record_usage(0, true).await;
                result?;
                self.audit(
                    forge_core::audit_actions::FILE_SFTP_UPLOAD,
                    json!({ "root": up.root, "path": up.path.to_string(), "size": up.next }),
                )
                .await;
            }
            Some(Open::Read { root, path, sent, .. }) => {
                self.record_usage(0, true).await;

                if sent > 0 {
                    self.audit(
                        forge_core::audit_actions::FILE_SFTP_DOWNLOAD,
                        json!({ "root": root, "path": path.to_string(), "bytes": sent }),
                    )
                    .await;
                }
            }
            Some(Open::Dir { .. }) => {}
            None => return Err(err(StatusCode::Failure, "invalid handle")),
        }

        Ok(ok(id))
    }

    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, Self::Error> {
        let (root, path, kind) =
            self.locate(&filename)?.ok_or_else(|| err(StatusCode::PermissionDenied, "cannot remove a root"))?;

        // Removed files go to the trash (containers have none).
        let op = FileOp::Delete { root: RootSpec::Node, path, permanent: kind == RootKind::Container };
        self.files.run(&self.actor, self.server, &root, op, Audit::Record).await?;

        Ok(ok(id))
    }

    async fn mkdir(&mut self, id: u32, path: String, _attrs: FileAttributes) -> Result<Status, Self::Error> {
        let (root, path, _) = self.locate(&path)?.ok_or_else(|| err(StatusCode::Failure, "already exists"))?;
        self.files
            .run(
                &self.actor,
                self.server,
                &root,
                FileOp::Mkdir { root: RootSpec::Node, path, parents: false },
                Audit::Record,
            )
            .await?;

        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, Self::Error> {
        let (root, path, kind) =
            self.locate(&path)?.ok_or_else(|| err(StatusCode::PermissionDenied, "cannot remove a root"))?;
        let list = FileOp::List { root: RootSpec::Node, path: path.clone(), offset: 0, limit: 1, hidden: true };
        if self.run(&root, list).await?["total"].as_u64().unwrap_or(1) > 0 {
            return Err(err(StatusCode::Failure, "the directory is not empty"));
        }

        let op = FileOp::Delete { root: RootSpec::Node, path, permanent: kind == RootKind::Container };
        self.files.run(&self.actor, self.server, &root, op, Audit::Record).await?;

        Ok(ok(id))
    }

    async fn rename(&mut self, id: u32, oldpath: String, newpath: String) -> Result<Status, Self::Error> {
        let (r1, from, _) =
            self.locate(&oldpath)?.ok_or_else(|| err(StatusCode::PermissionDenied, "cannot rename a root"))?;
        let (r2, to, _) =
            self.locate(&newpath)?.ok_or_else(|| err(StatusCode::PermissionDenied, "cannot rename a root"))?;

        if r1 != r2 {
            return Err(err(StatusCode::OpUnsupported, "move files within one folder tree; copy across them"));
        }

        let op = FileOp::Rename { root: RootSpec::Node, from, to, overwrite: false };
        self.files.run(&self.actor, self.server, &r1, op, Audit::Record).await?;

        Ok(ok(id))
    }
}

fn ok(id: u32) -> Status {
    Status { id, status_code: StatusCode::Ok, error_message: "Ok".into(), language_tag: "en-US".into() }
}
