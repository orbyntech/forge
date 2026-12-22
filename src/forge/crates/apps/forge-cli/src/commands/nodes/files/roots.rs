//! `forge nodes files roots`: browsing roots and approving extra ones.

use clap::Subcommand;
use reqwest::Method;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::encode::enc;
use crate::error::{CliError, Result};
use crate::out;
use crate::support::{DeletePrompt, confirm_delete};

use super::*;

#[derive(Subcommand, Debug)]
pub enum RootsCmd {
    /// Approve a folder as a root (`file.admin`): a service folder on
    /// the node, or a path in a container.
    Add {
        node: String,
        /// Node path (service) or the path inside the container.
        path: String,
        /// Name shown in the root list.
        #[arg(long)]
        label: String,
        /// `service` (a node folder) or `container`.
        #[arg(long, value_parser = ["service", "container"], default_value = "service")]
        kind: String,
        /// Full container id (container roots).
        #[arg(long)]
        container: Option<String>,
        /// Allow changes in this root (default: read-only).
        #[arg(long)]
        writable: bool,
        /// The service this folder belongs to (id).
        #[arg(long)]
        service: Option<String>,
    },
    /// Remove an approved root (by id, `fr_…`); files are not touched.
    Remove {
        node: String,
        root: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

/// A root as a table row: `PATH` from its spec, `ACCESS` read-only or read-write.
fn root_row(r: &Value) -> Value {
    let path = r["path"]
        .as_str()
        .or_else(|| r["base"].as_str())
        .or_else(|| r["spec"]["base"].as_str())
        .map_or_else(|| if r["kind"] == "node" { "/".to_owned() } else { "-".to_owned() }, str::to_owned);
    json!({
        "id": r["id"],
        "kind": r["kind"],
        "label": r["label"],
        "path": path,
        "access": if r["read_only"] == true { "read-only" } else { "read-write" },
    })
}

/// `forge nodes files roots …`: list a node's roots, or approve or drop one.
pub(super) async fn roots(g: &Global, mut api: Api, node: Option<String>, op: Option<RootsCmd>) -> Result<()> {
    match (node, op) {
        (Some(node), None) => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/roots", base(&id))).await?;

            if g.output.is_machine() {
                out::result(g.output, &v, None);
            } else {
                let rows: Vec<Value> = v["roots"].as_array().into_iter().flatten().map(root_row).collect();
                out::result(
                    g.output,
                    &Value::Array(rows),
                    Some(&[
                        ("ID", "/id"),
                        ("KIND", "/kind"),
                        ("LABEL", "/label"),
                        ("PATH", "/path"),
                        ("ACCESS", "/access"),
                    ]),
                );
            }
        }
        (_, Some(RootsCmd::Add { node, path, label, kind, container, writable, service })) => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(
                    &format!("{}/roots", base(&id)),
                    &json!({
                        "kind": kind,
                        "label": label,
                        "path": path,
                        "container": container,
                        "read_only": !writable,
                        "service_id": service,
                    }),
                )
                .await?;
            out::result(g.output, &v, None);
        }
        (_, Some(RootsCmd::Remove { node, root, yes })) => {
            let id = node_id(&mut api, &node).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove root {root} from {node}? Files stay; access through this root ends."),
                    expected: &root,
                    yes,
                },
            )?;
            let v = api.call(Method::DELETE, &format!("{}/roots/{}", base(&id), enc(&root)), None).await?;
            out::result(g.output, &v, None);
        }
        (None, None) => {
            return Err(CliError::usage("name a node: `forge nodes files roots <node>`"));
        }
    }

    Ok(())
}
