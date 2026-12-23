//! `forge swarm secrets | configs`: swarm secrets and configs.

use reqwest::Method;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::Col;
use crate::support::lookup::{cluster_id, enc};
use crate::support::resolve::read_text;
use crate::support::{DeletePrompt, confirm_delete};

use super::commands::ObjectCmd;
use super::common::show;

const OBJECT_COLS: &[Col] = &[
    ("NAME", "/name"),
    ("VERSION", "/version"),
    ("DOCKER NAME", "/docker_name"),
    ("USED BY", "/used_by"),
    ("MANAGED", "/managed"),
    ("CREATED", "/created_at"),
];

fn object_value(value_file: Option<&str>, vault: Option<&str>) -> Result<Value> {
    match (value_file, vault) {
        (Some(f), None) => Ok(json!({ "value": read_text(f)? })),
        (None, Some(v)) => Ok(json!({ "vault_item_id": v })),
        _ => Err(CliError::usage("give --value-file PATH (or -) or --from-vault ITEM")),
    }
}

pub(super) async fn objects(g: &Global, api: &mut Api, kind: &str, cmd: ObjectCmd) -> Result<()> {
    match cmd {
        ObjectCmd::Ls { cluster } => {
            let id = cluster_id(api, &cluster).await?;
            show(
                g,
                &api.get(&format!("/api/v1/clusters/{}/swarm/objects?kind={kind}", enc(&id))).await?,
                Some(OBJECT_COLS),
            )
        }
        ObjectCmd::Create { cluster, name, value_file, from_vault }
        | ObjectCmd::Rotate { cluster, name, value_file, from_vault } => {
            let id = cluster_id(api, &cluster).await?;
            let mut body = object_value(value_file.as_deref(), from_vault.as_deref())?;
            body["kind"] = json!(kind);
            body["name"] = json!(name);
            show(g, &api.post(&format!("/api/v1/clusters/{}/swarm/objects", enc(&id)), &body).await?, None)
        }
        ObjectCmd::Rm { cluster, docker_name, yes } => {
            let id = cluster_id(api, &cluster).await?;
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove {kind} {docker_name}?"), expected: &docker_name, yes },
            )?;
            let path = format!("/api/v1/clusters/{}/swarm/objects/{kind}/{}", enc(&id), enc(&docker_name));
            api.call(Method::DELETE, &path, None).await?;
            show(g, &json!({ "removed": docker_name }), None)
        }
        ObjectCmd::Prune { cluster, yes } => {
            let id = cluster_id(api, &cluster).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove every old {kind} version no service uses?"),
                    expected: &cluster,
                    yes,
                },
            )?;
            show(
                g,
                &api.post(&format!("/api/v1/clusters/{}/swarm/objects/prune", enc(&id)), &json!({ "kind": kind }))
                    .await?,
                None,
            )
        }
    }
}
