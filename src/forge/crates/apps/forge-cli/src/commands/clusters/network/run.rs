//! Runs a `forge clusters network` subcommand.

use std::collections::BTreeMap;
use std::time::Duration;

use forge_catalog::fabric::Cidr;
use reqwest::Method;
use serde_json::json;

use super::command::NetworkCmd;
use super::fetch::{suggestion, view, wait_settled};
use super::render::summary;
use super::spec::{SetArgs, merged_spec, parse_endpoint};
use super::views::{FabricInput, FabricSaved};
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::support::lookup::{cluster_id, enc, node_id};
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

pub async fn run(g: &Global, cmd: NetworkCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        NetworkCmd::Get { cluster } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let (raw, v) = view(&mut api, &id).await?;

            if g.output.is_machine() {
                out::result(g.output, &raw, None);
            } else {
                out::result(g.output, &summary(&cluster, &v), None);
            }

            Ok(())
        }
        NetworkCmd::Suggest { cluster, prefix } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let (raw, _) = suggestion(&mut api, &id, prefix).await?;
            out::result(g.output, &raw, None);

            Ok(())
        }
        NetworkCmd::Set { cluster, subnet, domain, port, endpoints } => {
            let subnet = subnet.map(|s| s.parse::<Cidr>().map_err(CliError::usage)).transpose()?;
            let parsed: Vec<(String, String)> = endpoints.iter().map(|e| parse_endpoint(e)).collect::<Result<_>>()?;
            let id = cluster_id(&mut api, &cluster).await?;
            let (_, current) = view(&mut api, &id).await?;

            let mut resolved = BTreeMap::new();

            for (node, addr) in parsed {
                resolved.insert(node_id(&mut api, &node).await?, addr);
            }

            let endpoints = if endpoints.is_empty() { None } else { Some(resolved) };

            // A new network takes the suggestion for what the flags leave out.
            let suggested = match (&current.spec, &subnet, &domain) {
                (None, None, _) | (None, _, None) => Some(suggestion(&mut api, &id, 16).await?.1),
                _ => None,
            };

            let args = SetArgs { subnet, domain, port, endpoints };
            let spec = merged_spec(current.spec.clone(), args, suggested.as_ref())?;
            let body = FabricInput { spec: &spec, pins: current.pins.clone().unwrap_or_else(|| json!([])) };
            let body = serde_json::to_value(&body)
                .map_err(|e| CliError::new(Exit::General, format!("cannot encode the network: {e}")))?;
            let raw = api.call(Method::PUT, &format!("/api/v1/clusters/{}/fabric", enc(&id)), Some(&body)).await?;

            if !g.output.is_machine() {
                crate::errln!(
                    "Saved {} ({}). Run `forge clusters network apply {cluster}` to bring the nodes to it.",
                    spec.subnet,
                    spec.domain
                );

                // The answer is informative only; an unreadable one changes nothing.
                if let Ok(saved) = serde_json::from_value::<FabricSaved>(raw.clone())
                    && saved.restarts_containers
                {
                    crate::errln!(
                        "The subnet moved: the container networks on {} are recreated on apply; redeploy their stacks afterwards.",
                        saved.redeploy_nodes.join(", ")
                    );
                }
            }

            out::result(g.output, &raw, None);

            Ok(())
        }
        NetworkCmd::Apply { cluster, wait, wait_timeout_secs, yes } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let (_, current) = view(&mut api, &id).await?;

            let Some(spec) = &current.spec else {
                return Err(CliError::new(
                    Exit::NotFound,
                    format!("cluster {cluster} has no network yet; save one with `forge clusters network set`"),
                ));
            };

            confirm(
                g,
                yes,
                &format!(
                    "Apply the network {} of cluster {cluster} to its {} node(s) ({})? Host networking changes there.",
                    spec.subnet,
                    current.members.len(),
                    t.server
                ),
            )?;
            let raw = api.post(&format!("/api/v1/clusters/{}/fabric/apply", enc(&id)), &json!({})).await?;

            if wait {
                return wait_settled(g, &mut api, &cluster, &id, Duration::from_secs(wait_timeout_secs)).await;
            }

            if !g.output.is_machine() {
                crate::errln!("Applying. Follow it with `forge clusters network get {cluster}`.");
            }

            out::result(g.output, &raw, None);

            Ok(())
        }
        NetworkCmd::Resync { cluster, node } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let server = node_id(&mut api, &node).await?;
            let path = format!("/api/v1/clusters/{}/fabric/nodes/{}/resync", enc(&id), enc(&server));
            api.post(&path, &json!({})).await?;

            if g.output.is_machine() {
                out::result(g.output, &json!({ "cluster_id": id, "server_id": server, "resync": "started" }), None);
            } else {
                crate::errln!("Retrying {node} now. Follow it with `forge clusters network get {cluster}`.");
            }

            Ok(())
        }
        NetworkCmd::Remove { cluster, yes } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let what = format!(
                "Remove the network of cluster {cluster} ({})? Containers on it lose their cluster addresses.",
                t.server
            );
            confirm_delete(g, &DeletePrompt { what: &what, expected: &cluster, yes })?;
            let raw = api.call(Method::DELETE, &format!("/api/v1/clusters/{}/fabric", enc(&id)), None).await?;
            out::result(g.output, &raw, None);

            Ok(())
        }
    }
}
