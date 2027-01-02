//! Runs the `forge docker resources` subcommands against a node.

use forge_catalog::docker_ops::{DockerOp, NetworkDriver, VolumeRemote};
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::{Col, Format, local_datetime};
use crate::support::lookup::{enc, node_id};
use crate::support::{DeletePrompt, confirm_delete};
use crate::{connect, target};

use super::resources::{DockerResCmd, Driver, ImageCmd, NetworkCmd, VolumeCmd};
use crate::support::container::{WaitFlags, job_or_wait, pairs, show};

const IMAGE_COLS: &[Col] = &[("ID", "/id"), ("TAGS", "/tags"), ("SIZE", "/size"), ("CREATED", "/created")];
const VOLUME_COLS: &[Col] =
    &[("NAME", "/name"), ("DRIVER", "/driver"), ("SCOPE", "/scope"), ("MANAGED", "/managed"), ("CREATED", "/created")];
const EVENT_COLS: &[Col] = &[
    ("TIME", "/time"),
    ("TYPE", "/type"),
    ("ACTION", "/action"),
    ("SIGNAL", "/signal"),
    ("EXIT", "/exit_code"),
    ("NAME", "/name"),
    ("ID", "/id"),
];
const NETWORK_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("DRIVER", "/driver"),
    ("SCOPE", "/scope"),
    ("SUBNETS", "/subnets"),
    ("CONTAINERS", "/containers"),
    ("PROTECTED", "/protected"),
];

/// Runs one op on `node` and prints the answer (or the job).
async fn op(g: &Global, api: &mut Api, node: &str, op: DockerOp, wait: Option<WaitFlags>) -> Result<()> {
    op.validate().map_err(CliError::usage)?;
    let id = node_id(api, node).await?;
    let body = serde_json::to_value(&op).map_err(|e| CliError::usage(e.to_string()))?;
    let v = api.post(&format!("/api/v1/servers/{}/docker/ops", enc(&id)), &body).await?;

    job_or_wait(g, api, v, wait.unwrap_or(WaitFlags { wait: false, timeout: 0 })).await
}

async fn list(g: &Global, api: &mut Api, node: &str, what: &str, cols: Option<&[Col]>) -> Result<()> {
    let id = node_id(api, node).await?;
    let v = api.get(&format!("/api/v1/servers/{}/docker/{what}", enc(&id))).await?;

    show(g, &v, cols)
}

/// A node's events; the table shows Docker's Unix seconds as a date.
/// `container` is the one asked for, named when nothing matched it.
async fn events(g: &Global, api: &mut Api, node: &str, what: &str, container: Option<&str>) -> Result<()> {
    let id = node_id(api, node).await?;
    let mut v = api.get(&format!("/api/v1/servers/{}/docker/{what}", enc(&id))).await?;

    if let Some(c) = container.filter(|_| v.as_array().is_some_and(Vec::is_empty)) {
        crate::errln!(
            "No events of a container or service called `{c}` on {node}. `forge docker ps` lists the names; --since-secs looks further back."
        );
    }

    if g.output == Format::Table {
        for e in v.as_array_mut().into_iter().flatten() {
            if let Some(secs) = e["time"].as_i64() {
                e["time"] = Value::from(local_datetime(secs * 1000));
            }
        }
    }

    show(g, &v, Some(EVENT_COLS))
}

pub async fn docker_resources(g: &Global, cmd: DockerResCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let api = &mut api;

    match cmd {
        DockerResCmd::Images { node } => list(g, api, &node, "images", Some(IMAGE_COLS)).await,
        DockerResCmd::Volumes { node } => list(g, api, &node, "volumes", Some(VOLUME_COLS)).await,
        DockerResCmd::Networks { node } => list(g, api, &node, "networks", Some(NETWORK_COLS)).await,
        DockerResCmd::DiskUsage { node } => list(g, api, &node, "disk-usage", None).await,
        DockerResCmd::Events { node, since_secs, event, container } => {
            let mut what = format!("events?since_secs={since_secs}");

            if !event.is_empty() {
                what += &format!("&event={}", enc(&event.join(",")));
            }

            if let Some(c) = &container {
                what += &format!("&container={}", enc(c));
            }

            events(g, api, &node, &what, container.as_deref()).await
        }
        DockerResCmd::Image(c) => image(g, api, c).await,
        DockerResCmd::Volume(c) => volume(g, api, c).await,
        DockerResCmd::Network(c) => network(g, api, c).await,
    }
}

async fn image(g: &Global, api: &mut Api, cmd: ImageCmd) -> Result<()> {
    match cmd {
        ImageCmd::Inspect { node, image } => op(g, api, &node, DockerOp::ImageInspect { id: image }, None).await,
        ImageCmd::History { node, image } => op(g, api, &node, DockerOp::ImageHistory { id: image }, None).await,
        ImageCmd::Pull { node, image, wait } => {
            op(g, api, &node, DockerOp::ImagePull { image, registry_auth: None }, Some(wait)).await
        }
        ImageCmd::Push { node, image, wait } => {
            op(g, api, &node, DockerOp::ImagePush { image, registry_auth: None }, Some(wait)).await
        }
        ImageCmd::Tag { node, image, repo, tag } => {
            op(g, api, &node, DockerOp::ImageTag { id: image, repo, tag }, None).await
        }
        ImageCmd::Remove { node, image, force, yes } => {
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove image {image} from {node}?"), expected: &image, yes },
            )?;
            op(g, api, &node, DockerOp::ImageRemove { id: image, force }, None).await
        }
        ImageCmd::Prune { node, all, yes } => {
            let what = if all { "every unused image" } else { "dangling images" };
            confirm_delete(g, &DeletePrompt { what: &format!("Remove {what} on {node}?"), expected: &node, yes })?;
            op(g, api, &node, DockerOp::ImagePrune { all }, None).await
        }
    }
}

async fn volume(g: &Global, api: &mut Api, cmd: VolumeCmd) -> Result<()> {
    match cmd {
        VolumeCmd::Inspect { node, name } => op(g, api, &node, DockerOp::VolumeInspect { name }, None).await,
        VolumeCmd::Create {
            node,
            name,
            labels,
            nfs_server,
            nfs_path,
            nfs_version,
            cifs_server,
            cifs_share,
            cifs_user,
            cifs_password_file,
            read_only,
        } => {
            let labels = pairs(&labels, "--label")?;

            let remote = match (nfs_server, cifs_server) {
                (Some(server), _) => Some(VolumeRemote::Nfs {
                    server,
                    path: nfs_path.unwrap_or_default(),
                    version: nfs_version,
                    read_only,
                }),
                (None, Some(server)) => Some(VolumeRemote::Cifs {
                    server,
                    share: cifs_share.unwrap_or_default(),
                    username: cifs_user,
                    password: cifs_password_file
                        .as_deref()
                        .map(crate::support::resolve::read_text)
                        .transpose()?
                        .map(|p| p.trim_end_matches(['\r', '\n']).to_owned()),
                    read_only,
                }),
                (None, None) => None,
            };

            op(g, api, &node, DockerOp::VolumeCreate { name, labels, remote }, None).await
        }
        VolumeCmd::Remove { node, name, force, yes } => {
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove volume {name} and its data on {node}?"), expected: &name, yes },
            )?;
            op(g, api, &node, DockerOp::VolumeRemove { name, force }, None).await
        }
        VolumeCmd::Prune { node, yes } => {
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove every unused volume and its data on {node}?"),
                    expected: &node,
                    yes,
                },
            )?;
            op(g, api, &node, DockerOp::VolumePrune {}, None).await
        }
    }
}

async fn network(g: &Global, api: &mut Api, cmd: NetworkCmd) -> Result<()> {
    match cmd {
        NetworkCmd::Inspect { node, network } => {
            op(g, api, &node, DockerOp::NetworkInspect { id: network }, None).await
        }
        NetworkCmd::Create { node, name, driver, subnet, gateway, internal, attachable, labels } => {
            let driver = match driver {
                Driver::Bridge => NetworkDriver::Bridge,
                Driver::Overlay => NetworkDriver::Overlay,
            };

            let labels = pairs(&labels, "--label")?;
            let o = DockerOp::NetworkCreate { name, driver, subnet, gateway, internal, attachable, labels };
            op(g, api, &node, o, None).await
        }
        NetworkCmd::Remove { node, network, yes } => {
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove network {network} on {node}?"), expected: &network, yes },
            )?;
            op(g, api, &node, DockerOp::NetworkRemove { id: network }, None).await
        }
        NetworkCmd::Connect { node, network, container } => {
            op(g, api, &node, DockerOp::NetworkConnect { network, container }, None).await
        }
        NetworkCmd::Disconnect { node, network, container, force } => {
            op(g, api, &node, DockerOp::NetworkDisconnect { network, container, force }, None).await
        }
        NetworkCmd::Prune { node, yes } => {
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove every unused network on {node}?"), expected: &node, yes },
            )?;
            op(g, api, &node, DockerOp::NetworkPrune {}, None).await
        }
    }
}
