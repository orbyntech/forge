//! Browsing a service's files.

use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::support::resolve_node;

use super::*;

/// The app root of `app` on node `server` (by service id, else by its folder).
pub(crate) async fn app_root(api: &mut Api, server: &str, app: &Value) -> Result<Option<String>> {
    let v = api.get(&format!("/api/v1/servers/{server}/files/roots")).await?;
    let id = service_id(app);
    let roots: Vec<&Value> = v["roots"].as_array().into_iter().flatten().collect();
    let by_id = roots.iter().find(|r| r["service_id"].as_str() == Some(id.as_str()));
    let suffix = format!("/{}", app["name"].as_str().unwrap_or_default());
    let by_path = || {
        roots.iter().find(|r| {
            r["kind"] == "service"
                && [&r["path"], &r["base"], &r["spec"]["base"]]
                    .iter()
                    .any(|p| p.as_str().is_some_and(|p| p.starts_with("/srv/forge/apps/") && p.ends_with(&suffix)))
        })
    };

    Ok(by_id.or_else(by_path).and_then(|r| r["id"].as_str().map(str::to_owned)))
}

/// `forge services files`: runs the file operation on each node with that
/// node's app root.
pub(crate) async fn app_files(g: &Global, api: &mut Api, app: &Value, nodes: &[String], op: AppFilesCmd) -> Result<()> {
    use crate::commands::nodes::files::FilesCmd;
    let name = app["name"].as_str().unwrap_or("?").to_owned();
    let mut targets: Vec<(String, String)> = Vec::new();

    if nodes.is_empty() {
        let names = crate::support::lookup::node_names(api).await;

        for i in app["instances"].as_array().into_iter().flatten() {
            let sid = i["server_id"].as_str().unwrap_or_default().to_owned();
            targets.push((names.get(&sid).cloned().unwrap_or_else(|| sid.clone()), sid));
        }
    } else {
        for n in nodes {
            let s = resolve_node(api, n).await?;
            targets.push((
                s["hostname"].as_str().unwrap_or(n).to_owned(),
                s["id"].as_str().unwrap_or_default().to_owned(),
            ));
        }
    }

    if targets.is_empty() {
        return Err(CliError::usage(format!(
            "{name} is placed on no node: run `forge services place {name} --node <node>` first"
        )));
    }

    let mut failed = Vec::new();

    for (label, sid) in &targets {
        let Some(root) = app_root(api, sid, app).await? else {
            failed.push(format!("{label}: no app root for {name} (deploy it there first)"));
            continue;
        };

        if !g.output.is_machine() && targets.len() > 1 {
            crate::errln!("== {label}");
        }

        let root = Some(root);
        let node = sid.clone();

        let cmd = match &op {
            AppFilesCmd::Ls { path, all } => {
                FilesCmd::Ls { node, path: path.clone(), root, all: *all, hidden: false, limit: 1000, offset: 0 }
            }
            AppFilesCmd::Upload { local, remote, overwrite } => FilesCmd::Upload {
                node,
                local: local.clone(),
                remote: remote.clone(),
                root,
                overwrite: *overwrite,
                if_version: None,
            },
            AppFilesCmd::Extract { archive, dest, replace } => {
                FilesCmd::Extract { node, archive: archive.clone(), dest: dest.clone(), root, replace: *replace }
            }
            AppFilesCmd::Mkdir { path, parents } => {
                FilesCmd::Mkdir { node, path: path.clone(), root, parents: *parents }
            }
        };

        if let Err(e) = Box::pin(crate::commands::nodes::files::run(g, cmd)).await {
            failed.push(format!("{label}: {}", e.message));
        }
    }

    if failed.is_empty() {
        Ok(())
    } else {
        Err(CliError::new(Exit::General, failed.join("; ")).with_code("partial_failure"))
    }
}
