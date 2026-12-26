//! Bearer token challenges: where to ask, and who may get the credential.

use forge_core::registries::DOCKER_HUB;

use crate::ImageRef;

/// Docker Hub's token service.
const DOCKER_HUB_AUTH: &str = "auth.docker.io";

/// `Bearer realm="…",service="…",scope="…"` as a token URL (HTTPS only).
pub fn token_url(challenge: &str) -> Option<String> {
    let rest = challenge.trim().strip_prefix("Bearer ")?;
    let mut realm = None;
    let mut query = Vec::new();

    for part in rest.split(',') {
        let (k, v) = part.trim().split_once('=')?;
        let v = v.trim().trim_matches('"');

        match k {
            "realm" => realm = Some(v.to_owned()),
            "service" | "scope" => query.push(format!("{k}={}", urlencoding(v))),
            _ => {}
        }
    }

    let realm = realm.filter(|r| r.starts_with("https://"))?;

    Some(if query.is_empty() { realm } else { format!("{realm}?{}", query.join("&")) })
}

/// Whether the token `realm` may receive `r`'s stored credential: only the
/// registry itself, or Docker Hub's token service for Docker Hub.
pub(crate) fn realm_trusted(r: &ImageRef, realm: &str) -> bool {
    let Ok(u) = url::Url::parse(realm) else { return false };
    let Some(host) = u.host_str() else { return false };
    let host = u.port().map_or_else(|| host.to_owned(), |p| format!("{host}:{p}"));

    u.scheme() == "https" && (host == r.host || (r.host == DOCKER_HUB && host == DOCKER_HUB_AUTH))
}

fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
