//! Pulling images and classifying pull failures.

use std::path::Path;
use std::time::Duration;

use forge_catalog::AppSpec;
use forge_catalog::swarm::RegistryAuth;
use serde_json::Value;

use crate::docker;
use crate::error::{AgentError, AgentResult};

/// Pulls an image through the Docker socket at `socket`, with Docker's
/// `X-Registry-Auth` when the image's registry needs credentials (`auth`,
/// from the signed command; never logged). A registry that times out or
/// drops the connection is tried again (three attempts in about 30 s), so
/// one network blip does not fail a deploy. A refusal (unauthorized,
/// denied) fails at once with a message that names the registry host;
/// other errors (unknown image) fail at once too.
pub(crate) async fn pull(socket: &Path, from: &str, tag: &str, auth: Option<&RegistryAuth>) -> AgentResult<()> {
    let path = format!("/images/create?fromImage={from}&tag={tag}");
    let header = auth.map(|a| a.0.as_str());
    let mut last = String::new();

    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(5 * attempt * attempt)).await;
        }

        let e = match docker::api_with_registry_auth(socket, "POST", &path, header, Duration::from_secs(20 * 60)).await
        {
            Ok(_) => return Ok(()),
            Err(e) => e,
        };

        let text = e.to_string();

        if refused_pull_error(&text) {
            return Err(refused_pull(from, tag, auth.is_some(), &text));
        }

        if !transient_pull_error(&text) {
            return Err(e);
        }

        last = text;
    }

    Err(AgentError::tool(format!("pulling {from}:{tag} failed three times: {last}")))
}

/// A registry that refused the credentials, or wanted some.
pub(crate) fn refused_pull_error(e: &str) -> bool {
    let e = e.to_ascii_lowercase();
    ["unauthorized", "denied", "authentication required", "no basic auth credentials"].iter().any(|m| e.contains(m))
}

/// What a refused pull says: the registry host and what to check in Forge,
/// never the credential.
pub(crate) fn refused_pull(from: &str, tag: &str, had_auth: bool, docker: &str) -> AgentError {
    let host = forge_core::registries::image_host(from);

    let text = if had_auth {
        format!(
            "the registry {host} refused the credentials Forge has for it while pulling {from}:{tag}; check the registry for {host} in Forge (Settings > Registries): its user name, and a token that may read this image ({docker})"
        )
    } else {
        format!(
            "the registry {host} refused to pull {from}:{tag} without credentials (or the image does not exist); for a private image add a registry for {host} in Forge (Settings > Registries, or forge registries add) and deploy again ({docker})"
        )
    };

    AgentError::denied(text)
}

/// A registry error worth another try: timeouts and dropped connections.
pub(crate) fn transient_pull_error(e: &str) -> bool {
    let e = e.to_ascii_lowercase();
    [
        "timeout",
        "timed out",
        "connection reset",
        "connection refused",
        "eof",
        "tls handshake",
        "temporary failure",
        "i/o timeout",
        "502",
        "503",
        "504",
    ]
    .iter()
    .any(|m| e.contains(m))
}

/// `(fromImage, tag, reference)` for pulling and running `image`:
/// `repo:tag`, `repo@sha256:…` or `repo:tag@sha256:…` (pulled by digest).
pub(crate) fn pull_ref(image: &str) -> (String, String, String) {
    if let Some((name, digest)) = image.split_once('@') {
        // The tag is for people; the digest decides what runs.
        let repo = match name.rsplit_once(':') {
            Some((n, t)) if !t.contains('/') => n,
            _ => name,
        };

        return (repo.to_owned(), digest.to_owned(), format!("{repo}@{digest}"));
    }

    match image.rsplit_once(':') {
        Some((n, t)) if !t.contains('/') => (n.to_owned(), t.to_owned(), image.to_owned()),
        _ => (image.to_owned(), "latest".to_owned(), format!("{image}:latest")),
    }
}

/// The numeric `uid[:gid]` a container runs as: the spec's `user`, else the
/// image's `USER`. Names are skipped: they resolve in the image's own
/// passwd file, not the host's.
pub(crate) async fn container_ids(spec: &AppSpec, image_ref: &str) -> Option<(u32, Option<u32>)> {
    if !spec.user.is_empty() {
        return numeric_user(&spec.user);
    }

    let v = docker::api("GET", &format!("/images/{image_ref}/json"), None, Duration::from_secs(15)).await.ok()??;

    numeric_user(v.pointer("/Config/User")?.as_str()?)
}

/// Parses `uid` or `uid:gid`; `None` for names, empty or root.
pub(crate) fn numeric_user(user: &str) -> Option<(u32, Option<u32>)> {
    let (u, g) = user.split_once(':').map_or((user, None), |(u, g)| (u, Some(g)));
    let uid: u32 = u.parse().ok().filter(|&id| id != 0)?;

    let gid = match g {
        Some(g) => Some(g.parse().ok()?),
        None => None,
    };

    Some((uid, gid))
}

/// The registry digest (`sha256:…`) of a pulled image, from its RepoDigests.
pub(crate) async fn image_digest(image: &str) -> Option<String> {
    let (_, _, reference) = pull_ref(image);
    let v = docker::api("GET", &format!("/images/{reference}/json"), None, Duration::from_secs(15)).await.ok()??;

    v["RepoDigests"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find_map(|d| d.split_once('@').map(|(_, h)| h.to_owned()))
}
