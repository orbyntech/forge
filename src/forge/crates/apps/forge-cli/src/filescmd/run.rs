//! Dispatching `forge nodes files` subcommands.

use std::io::{Read as _, Write as _};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::Method;
use serde_json::json;

use crate::api::Api;
use crate::cmds::{confirm, resolve_node};
use crate::encode::enc;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Format};
use crate::{Global, connect, target};

use super::*;

pub(super) async fn node_id(api: &mut Api, node: &str) -> Result<String> {
    Ok(resolve_node(api, node).await?["id"].as_str().unwrap_or_default().to_owned())
}

/// The files API of one node.
pub(super) fn base(id: &str) -> String {
    format!("/api/v1/servers/{id}/files")
}

pub async fn run(g: &Global, cmd: FilesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        FilesCmd::Roots { node, op } => roots(g, api, node, op).await?,
        FilesCmd::Ls { node, path, root, all, hidden, limit, offset } => {
            let id = node_id(&mut api, &node).await?;
            let q = query(
                root.as_deref(),
                &path,
                &[
                    ("limit", limit.to_string()),
                    ("offset", offset.to_string()),
                    ("hidden", (all || hidden).to_string()),
                ],
            );
            let mut v = api.get(&format!("{}/list{q}", base(&id))).await?;

            if g.output == Format::Table {
                let mut entries = v["entries"].take();
                decorate(&mut entries);
                out::result(g.output, &entries, Some(ENTRY_COLS));

                if let Some(total) = v["total"].as_u64().filter(|n| *n > u64::from(offset) + u64::from(limit)) {
                    crate::errln!(
                        "showing {}–{} of {total} · next: --offset {}",
                        offset + 1,
                        offset + limit,
                        offset + limit
                    );
                }
            } else {
                out::result(g.output, &v, None);
            }
        }
        FilesCmd::Stat { node, path, root } => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/stat{}", base(&id), query(root.as_deref(), &path, &[]))).await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Hash { node, path, root } => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/hash{}", base(&id), query(root.as_deref(), &path, &[]))).await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Cat { node, path, root, max_bytes } => {
            let id = node_id(&mut api, &node).await?;
            let mut offset = 0u64;
            let mut version: Option<String> = None;
            let mut stdout = std::io::stdout().lock();

            loop {
                let mut extra = vec![("offset", offset.to_string())];

                if let Some(v) = &version {
                    // Pin the version: a file changing mid-read fails instead of mixing.
                    extra.push(("version", v.clone()));
                }

                let v = api.get(&format!("{}/read{}", base(&id), query(root.as_deref(), &path, &extra))).await?;
                let data = STANDARD
                    .decode(v["content_b64"].as_str().unwrap_or_default())
                    .map_err(|_| CliError::new(Exit::General, "bad content from the server"))?;
                let room = usize::try_from(max_bytes.saturating_sub(offset)).unwrap_or(usize::MAX);
                crate::history::capture::tee(&data[..data.len().min(room)]);
                stdout.write_all(&data[..data.len().min(room)])?;
                offset += data.len() as u64;
                version = v["version"].as_str().map(str::to_owned);

                if v["eof"] == true || data.is_empty() {
                    break;
                }

                if offset >= max_bytes {
                    crate::errln!("forge: stopped at {max_bytes} bytes (use --max-bytes or `files download`)");
                    break;
                }
            }
        }
        FilesCmd::Download { node, remote, local, root, force } => {
            let id = node_id(&mut api, &node).await?;
            refuse_existing(&local, force)?;
            let mut resp = api
                .send(Method::GET, &format!("{}/download{}", base(&id), query(root.as_deref(), &remote, &[])), None)
                .await?;

            // Write to a temp file next to the target, then rename: no half files.
            let n = save_to(&mut resp, &local).await?;
            out::result(g.output, &json!({ "file": local, "bytes": n }), None);
        }
        FilesCmd::Upload { node, local, remote, root, overwrite, if_version } => {
            let id = node_id(&mut api, &node).await?;
            let size =
                std::fs::metadata(&local).map_err(|e| CliError::usage(format!("{}: {e}", local.display())))?.len();

            let ow = match (overwrite, if_version) {
                (_, Some(v)) => json!({ "version": v }),
                (true, None) => json!("always"),
                (false, None) => json!("never"),
            };

            let up = api
                .post(
                    &format!("{}/uploads", base(&id)),
                    &json!({ "root": root, "path": remote, "size": size, "overwrite": ow }),
                )
                .await
                .map_err(|e| {
                    if e.exit == Exit::Conflict && !overwrite {
                        CliError {
                            message: format!("{} ({remote} exists: pass --overwrite to replace it)", e.message),
                            ..e
                        }
                    } else {
                        name_missing_folder(e, &remote, &node, false)
                    }
                })?;
            let up_id = up["id"].as_str().ok_or_else(|| CliError::new(Exit::General, "upload not started"))?.to_owned();
            let chunk = usize::try_from(up["chunk_size"].as_u64().unwrap_or(256 * 1024)).unwrap_or(256 * 1024);
            let mut file = std::fs::File::open(&local)?;
            let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
            let mut buf = vec![0u8; chunk];
            let mut offset = 0u64;
            let result: Result<()> = async {
                loop {
                    let n = file.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }

                    ctx.update(&buf[..n]);
                    api.send_bytes(
                        Method::PUT,
                        &format!("{}/uploads/{up_id}?offset={offset}", base(&id)),
                        buf[..n].to_vec(),
                    )
                    .await?;
                    offset += n as u64;

                    if size > 0 && g.output == Format::Table {
                        crate::errp!("\r{:>3}%  {offset}/{size} bytes", offset * 100 / size);
                    }
                }

                Ok(())
            }
            .await;

            if g.output == Format::Table {
                crate::errln!();
            }

            if let Err(e) = result {
                let _ = api.send(Method::DELETE, &format!("{}/uploads/{up_id}", base(&id)), None).await;
                return Err(e);
            }

            let sha = hex::encode(ctx.finish());
            let v = api.post(&format!("{}/uploads/{up_id}/commit", base(&id)), &json!({ "sha256": sha })).await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Mkdir { node, path, root, parents } => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(&format!("{}/mkdir", base(&id)), &json!({ "root": root, "path": path, "parents": parents }))
                .await
                .map_err(|e| name_missing_folder(e, &path, &node, !parents))?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Mv { node, from, to, root, overwrite } => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(
                    &format!("{}/move", base(&id)),
                    &json!({ "root": root, "from": from, "to": to, "overwrite": overwrite }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Cp { node, from, to, root, overwrite } => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(
                    &format!("{}/copy", base(&id)),
                    &json!({ "root": root, "from": from, "to": to, "overwrite": overwrite }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Rm { node, path, root, permanent, yes } => {
            let id = node_id(&mut api, &node).await?;
            let what = if permanent { "Permanently delete" } else { "Move to trash" };
            confirm(g, yes, &format!("{what} {path} on {node}?"))?;
            let v = api
                .post(&format!("{}/delete", base(&id)), &json!({ "root": root, "path": path, "permanent": permanent }))
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Save { node, path, root, from, if_version } => {
            let id = node_id(&mut api, &node).await?;

            let content = match from {
                Some(p) => std::fs::read(&p).map_err(|e| CliError::usage(format!("{}: {e}", p.display())))?,
                None => {
                    let mut b = Vec::new();
                    std::io::stdin().read_to_end(&mut b)?;
                    b
                }
            };

            let v = api
                .post(
                    &format!("{}/save", base(&id)),
                    &json!({ "root": root, "path": path, "content_b64": STANDARD.encode(&content), "version": if_version }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Search { node, path, root, name, content, regex, case_sensitive } => {
            let id = node_id(&mut api, &node).await?;

            if name.is_none() && content.is_none() {
                return Err(CliError::usage("give --name and/or --content"));
            }

            let spec = json!({
                "name": name.unwrap_or_default(),
                "content": content.unwrap_or_default(),
                "regex": regex,
                "case_sensitive": case_sensitive,
            });
            let v = api
                .post(&format!("{}/search", base(&id)), &json!({ "root": root, "path": path, "spec": spec }))
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Revisions { node, path, root } => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/revisions{}", base(&id), query(root.as_deref(), &path, &[]))).await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Trash(cmd) => trash(g, api, cmd).await?,
        FilesCmd::Touch { node, path, root } => {
            let id = node_id(&mut api, &node).await?;

            // No version: the node creates the file and refuses an existing one.
            let v = api
                .post(&format!("{}/save", base(&id)), &json!({ "root": root, "path": path, "content_b64": "" }))
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Rename { node, path, new_name, root, overwrite } => {
            let id = node_id(&mut api, &node).await?;
            let to = sibling(&path, &new_name)?;
            let v = api
                .post(
                    &format!("{}/move", base(&id)),
                    &json!({ "root": root, "from": path, "to": to, "overwrite": overwrite }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Chmod { node, mode, path, root, recursive, dry_run } => {
            let mode = parse_mode(&mode)?;
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(
                    &format!("{}/chmod", base(&id)),
                    &json!({ "root": root, "path": path, "mode": mode, "recursive": recursive, "dry_run": dry_run }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Chown { node, spec, path, root, recursive, dry_run } => {
            let (owner, group) = parse_owner(&spec)?;
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(
                    &format!("{}/chown", base(&id)),
                    &json!({
                        "root": root, "path": path, "owner": owner, "group": group,
                        "recursive": recursive, "dry_run": dry_run,
                    }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Acl { node, path, root } => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/acl{}", base(&id), query(root.as_deref(), &path, &[]))).await?;
            match (g.output, v["acl"].as_str()) {
                (Format::Table, Some(acl)) => crate::outln!("{acl}"),
                _ => out::result(g.output, &v, None),
            }
        }
        FilesCmd::Compress { node, dest, sources, root } => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(&format!("{}/compress", base(&id)), &json!({ "root": root, "sources": sources, "dest": dest }))
                .await?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Extract { node, archive, dest, root, replace } => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(
                    &format!("{}/extract", base(&id)),
                    &json!({ "root": root, "archive": archive, "dest": dest, "replace": replace }),
                )
                .await
                .map_err(|e| {
                    if e.exit == Exit::Conflict && !replace {
                        CliError { message: format!("{} (pass --replace to swap the folder {dest})", e.message), ..e }
                    } else {
                        e
                    }
                })?;
            out::result(g.output, &v, None);
        }
        FilesCmd::Bulk { node, action, paths, to, root, overwrite, yes } => {
            if matches!(action, BulkAction::Copy | BulkAction::Move) != to.is_some() {
                return Err(CliError::usage("copy and move need --to; trash and delete take no --to"));
            }

            let id = node_id(&mut api, &node).await?;

            if matches!(action, BulkAction::Trash | BulkAction::Delete) {
                let what = if action == BulkAction::Delete { "Permanently delete" } else { "Move to trash" };
                confirm(g, yes, &format!("{what} {} entries on {node}?", paths.len()))?;
            }

            let v = api
                .post(
                    &format!("{}/bulk", base(&id)),
                    &json!({ "root": root, "action": action.as_str(), "paths": paths, "to": to, "overwrite": overwrite }),
                )
                .await?;

            if g.output == Format::Table {
                out::result(g.output, &v["results"], Some(&[("OK", "/ok"), ("PATH", "/path"), ("ERROR", "/error")]));
            } else {
                out::result(g.output, &v, None);
            }

            let failed = v["failed"].as_u64().unwrap_or(0);
            if failed > 0 {
                return Err(CliError::new(Exit::General, format!("{failed} of {} entries failed", paths.len())));
            }
        }
        FilesCmd::Archive { node, local, paths, root, format, force } => {
            if format != "zip" && format != "tar_gz" {
                return Err(CliError::usage("--format is zip or tar_gz"));
            }

            refuse_existing(&local, force)?;
            let id = node_id(&mut api, &node).await?;
            let made = api
                .post(&format!("{}/archive", base(&id)), &json!({ "root": root, "paths": paths, "format": format }))
                .await?;
            let temp = made["temp_id"].as_str().ok_or_else(|| CliError::new(Exit::General, "no archive was made"))?;
            let q = root.map(|r| format!("?root={}", enc(&r))).unwrap_or_default();
            let mut resp = api.send(Method::GET, &format!("{}/archive/{}{q}", base(&id), enc(temp)), None).await?;
            let n = save_to(&mut resp, &local).await?;
            out::result(g.output, &json!({ "file": local, "bytes": n, "entries": made["entries"] }), None);
        }
        FilesCmd::Sftp(cmd) => sftp(g, api, cmd).await?,
    }

    Ok(())
}
