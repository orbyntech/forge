//! Pulling images and classifying pull failures.

use std::path::Path;
use std::time::Duration;

use forge_catalog::AppSpec;
use forge_catalog::swarm::RegistryAuth;
use serde_json::Value;

use super::error::{AppsError, AppsResult};
use crate::docker;

/// Pulls an image through the Docker socket at `socket`, with Docker's
/// `X-Registry-Auth` when the image's registry needs credentials (`auth`,
/// from the signed command; never logged). A registry that times out or
/// drops the connection is tried again (three attempts in about 30 s), so
/// one network blip does not fail a deploy. A refusal (unauthorized,
/// denied) fails at once with a message that names the registry host;
/// other errors (unknown image) fail at once too.
pub(crate) async fn pull(socket: &Path, from: &str, tag: &str, auth: Option<&RegistryAuth>) -> AppsResult<()> {
    let path = format!("/images/create?fromImage={from}&tag={tag}");
    let header = auth.map(|a| a.0.as_str());
    let mut last = String::new();

    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(5 * attempt * attempt)).await;
        }

        let e = match docker::api_with_registry_auth(socket, "POST", &path, header, Duration::from_secs(20 * 60)).await
        {
            Ok(Some(_)) => return Ok(()),
            // No such image there. One built on the node itself still runs;
            // otherwise the deploy ends here, before the old copy stops.
            Ok(None) if on_node(socket, &image_ref(from, tag)).await => return Ok(()),
            Ok(None) => return Err(AppsError::ImageNotFound { image: image_ref(from, tag) }),
            Err(e) => e,
        };

        let text = e.to_string();

        if refused_pull_error(&text) {
            return Err(refused_pull(from, tag, auth.is_some(), &text));
        }

        if !transient_pull_error(&text) {
            return Err(e.into());
        }

        last = text;
    }

    Err(AppsError::PullRetries { from: from.to_owned(), tag: tag.to_owned(), last })
}

/// `from` at `tag`, which may be a digest.
fn image_ref(from: &str, tag: &str) -> String {
    format!("{from}{}{tag}", if tag.starts_with("sha256:") { '@' } else { ':' })
}

/// Whether the node has the image `reference`.
async fn on_node(socket: &Path, reference: &str) -> bool {
    let path = format!("/images/{reference}/json");
    let here = docker::call_at(socket, "GET", &path, None, Duration::from_secs(15)).await;

    here.is_ok_and(|(status, _)| status == 200)
}

/// Makes `image` available. One named by digest that the node already has
/// cannot have changed, so the registry is not asked: a redeploy or a
/// rollback also works while the registry is away. A tag is always looked
/// up; Docker then downloads only the layers the node lacks.
pub(crate) async fn fetch(socket: &Path, image: &str, auth: Option<&RegistryAuth>) -> AppsResult<()> {
    let (from, tag, reference) = pull_ref(image);

    if tag.starts_with("sha256:") && on_node(socket, &reference).await {
        return Ok(());
    }

    pull(socket, &from, &tag, auth).await
}

/// A registry that refused the credentials, or wanted some.
pub(crate) fn refused_pull_error(e: &str) -> bool {
    let e = e.to_ascii_lowercase();
    ["unauthorized", "denied", "authentication required", "no basic auth credentials"].iter().any(|m| e.contains(m))
}

/// What a refused pull says: the registry host and what to check in Forge,
/// never the credential.
pub(crate) fn refused_pull(from: &str, tag: &str, had_auth: bool, docker: &str) -> AppsError {
    let host = forge_core::registries::image_host(from);
    let (from, tag, docker) = (from.to_owned(), tag.to_owned(), docker.to_owned());

    if had_auth {
        AppsError::PullCredentialsRefused { host, from, tag, docker }
    } else {
        AppsError::PullRefused { host, from, tag, docker }
    }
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
