//! [`run`]: one Docker image, volume or network operation, and the event log.

use forge_catalog::docker_ops::DockerOp;
use serde_json::{Value, json};

use crate::apps::error::AppsError;
use crate::error::AgentResult;

use super::{
    EventLog, MAX_EVENTS, NO_AUTH, QUICK, SLOW, call, disk_usage, enc, event_lines, foreign_container, foreign_volume,
    get, history_view, image_detail, image_unused_by_forge, image_users, image_view, network_view, subnet_free,
    transfer, unprotected_network, volume_users, volume_view,
};

pub async fn run(op: &DockerOp, log: &EventLog) -> AgentResult<Value> {
    match op {
        DockerOp::DiskUsage {} => Ok(disk_usage(&get("/system/df").await?)),
        DockerOp::Images {} => {
            // Docker reports `Containers: -1` (not computed) on a plain image
            // list, so the users are counted from every container, stopped too.
            let images = get("/images/json").await?;
            let containers = get("/containers/json?all=1").await?;
            let used = image_users(&containers);

            Ok(json!(images.as_array().map(|a| {
                a.iter()
                    .map(|img| {
                        let mut view = image_view(img);
                        let users = used.get(img["Id"].as_str().unwrap_or_default()).cloned().unwrap_or_default();
                        view["containers"] = json!(users.len());
                        view["used_by"] = json!(users);
                        view
                    })
                    .collect::<Vec<_>>()
            })))
        }
        DockerOp::ImageInspect { id } => Ok(image_detail(&get(&format!("/images/{}/json", enc(id))).await?)),
        DockerOp::ImageHistory { id } => {
            let h = get(&format!("/images/{}/history", enc(id))).await?;
            Ok(json!(h.as_array().map(|a| a.iter().map(history_view).collect::<Vec<_>>())))
        }
        DockerOp::ImageRemove { id, force } => {
            if *force {
                image_unused_by_forge(id).await?;
            }

            call("DELETE", &format!("/images/{}?force={force}", enc(id)), None, None, QUICK).await
        }
        DockerOp::ImagePrune { all } => {
            let filter = enc(&json!({ "dangling": [if *all { "false" } else { "true" }] }).to_string());
            call("POST", &format!("/images/prune?filters={filter}"), None, None, SLOW).await
        }
        DockerOp::ImageTag { id, repo, tag } => {
            let path = format!("/images/{}/tag?repo={}&tag={}", enc(id), enc(repo), enc(tag));
            call("POST", &path, None, None, QUICK).await.map(|_| json!({ "tagged": format!("{repo}:{tag}") }))
        }
        DockerOp::ImagePull { image, registry_auth } => {
            let path = format!("/images/create?fromImage={}", enc(image));
            transfer("POST", &path, registry_auth.as_deref()).await?;
            Ok(json!({ "pulled": image }))
        }
        DockerOp::ImagePush { image, registry_auth } => {
            let (name, tag) = split_tag(image);
            let path = format!("/images/{}/push?tag={}", enc(name), enc(tag));
            transfer("POST", &path, Some(registry_auth.as_deref().unwrap_or(NO_AUTH))).await?;
            Ok(json!({ "pushed": image }))
        }
        DockerOp::Volumes {} => {
            let v = get("/volumes").await?;
            let containers = get("/containers/json?all=1").await?;
            let used = volume_users(&containers);
            Ok(json!(v["Volumes"].as_array().map(|a| {
                a.iter()
                    .map(|vol| {
                        let mut view = volume_view(vol);
                        let name = vol["Name"].as_str().unwrap_or_default();
                        view["used_by"] = json!(used.get(name).cloned().unwrap_or_default());
                        view
                    })
                    .collect::<Vec<_>>()
            })))
        }
        DockerOp::VolumeInspect { name } => Ok(volume_view(&get(&format!("/volumes/{}", enc(name))).await?)),
        DockerOp::VolumeCreate { name, labels, remote } => {
            // Local driver; the only options are a checked NFS or CIFS share
            // (free-form options can bind host paths).
            let mut body = json!({ "Name": name, "Driver": "local", "Labels": labels });

            if let Some(r) = remote {
                r.validate().map_err(AppsError::Rejected)?;
                body["DriverOpts"] = json!(r.driver_opts());
            }

            call("POST", "/volumes/create", Some(&body), None, QUICK).await.map(|v| volume_view(&v))
        }
        DockerOp::VolumeRemove { name, force } => {
            foreign_volume(name).await?;
            call("DELETE", &format!("/volumes/{}?force={force}", enc(name)), None, None, QUICK)
                .await
                .map(|_| json!({ "removed": name }))
        }
        DockerOp::VolumePrune {} => call("POST", "/volumes/prune", None, None, SLOW).await,
        DockerOp::Networks {} => {
            Ok(json!(get("/networks").await?.as_array().map(|a| a.iter().map(network_view).collect::<Vec<_>>())))
        }
        DockerOp::NetworkInspect { id } => Ok(network_view(&get(&format!("/networks/{}", enc(id))).await?)),
        DockerOp::NetworkCreate { name, driver, subnet, gateway, internal, attachable, labels } => {
            let mut body = json!({
                "Name": name, "Driver": driver.as_str(), "Internal": internal, "Attachable": attachable,
                "CheckDuplicate": true, "Labels": labels,
            });

            if let Some(subnet) = subnet {
                subnet_free(subnet).await?;
                let mut cfg = json!({ "Subnet": subnet });

                if let Some(g) = gateway {
                    cfg["Gateway"] = json!(g);
                }

                body["IPAM"] = json!({ "Driver": "default", "Config": [cfg] });
            }

            call("POST", "/networks/create", Some(&body), None, QUICK).await
        }
        DockerOp::NetworkRemove { id } => {
            let n = unprotected_network(id).await?;
            let real = n["Id"].as_str().unwrap_or(id);
            call("DELETE", &format!("/networks/{}", enc(real)), None, None, QUICK)
                .await
                .map(|_| json!({ "removed": id }))
        }
        DockerOp::NetworkConnect { network, container } => {
            let n = unprotected_network(network).await?;
            foreign_container(container).await?;
            let real = n["Id"].as_str().unwrap_or(network);
            let body = json!({ "Container": container });
            call("POST", &format!("/networks/{}/connect", enc(real)), Some(&body), None, QUICK)
                .await
                .map(|_| json!({ "connected": container }))
        }
        DockerOp::NetworkDisconnect { network, container, force } => {
            let n = unprotected_network(network).await?;
            foreign_container(container).await?;
            let real = n["Id"].as_str().unwrap_or(network);
            let body = json!({ "Container": container, "Force": force });
            call("POST", &format!("/networks/{}/disconnect", enc(real)), Some(&body), None, QUICK)
                .await
                .map(|_| json!({ "disconnected": container }))
        }
        DockerOp::NetworkPrune {} => {
            // Forge's own networks stay, even while unused between deploys.
            let filter = enc(&json!({ "label!": ["forge.managed=true"] }).to_string());
            call("POST", &format!("/networks/prune?filters={filter}"), None, None, SLOW).await
        }
        DockerOp::Events { since_secs } => events(*since_secs, log).await,
    }
}

/// `name[:tag]` → (`name`, `tag`), `latest` when absent. A `:` in a
/// registry host (before the last `/`) is not a tag.
pub(super) fn split_tag(image: &str) -> (&str, &str) {
    match image.rsplit_once(':') {
        Some((n, t)) if !t.contains('/') => (n, t),
        _ => (image, "latest"),
    }
}

pub(super) fn unix_secs() -> AgentResult<u64> {
    Ok(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(AppsError::Clock)?.as_secs())
}

async fn events(since_secs: u32, log: &EventLog) -> AgentResult<Value> {
    let now = unix_secs()?;
    let since = now.saturating_sub(u64::from(since_secs));

    if let Some(kept) = log.since(since) {
        return Ok(Value::Array(kept));
    }

    // Not followed (yet): what Docker itself still has.
    let path = format!("/events?since={since}&until={now}");

    // Streamed, keeping only the newest MAX_EVENTS lines.
    let mut newest: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    crate::docker::call_lines("GET", &path, None, QUICK, |line| {
        if newest.len() == MAX_EVENTS {
            newest.pop_front();
        }

        newest.push_back(line.to_owned());
    })
    .await?;

    Ok(json!(event_lines(&newest.into_iter().collect::<Vec<_>>().join("\n"))))
}
