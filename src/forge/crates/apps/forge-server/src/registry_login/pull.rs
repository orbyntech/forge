//! Whether a credential may pull an image. Signing in proves only that the
//! registry knows the user: a token without the right to read packages signs
//! in just as well. So the check asks for the image's manifest, which is how
//! a pull starts, over the same pinned connections as the sign-in.

use forge_core::registries::{PullCheck, RegistryCheckStatus, RegistryLoginSecret};
use forge_registry::{ImageRef, MANIFEST_TYPES, token_url};
use reqwest::header::{ACCEPT, WWW_AUTHENTICATE};
use reqwest::{Response, StatusCode};
use serde::Deserialize;

use super::{Stop, api_host, ask_token, name_port, pinned, unreachable};

/// What a token service answers: the token under either name, or both.
#[derive(Deserialize)]
struct Answer {
    token: Option<String>,
    access_token: Option<String>,
}

impl Answer {
    fn token(self) -> Option<String> {
        self.token.or(self.access_token).filter(|t| !t.is_empty())
    }
}

/// The registry host of `image` and the URL of its manifest.
fn manifest(image: &str) -> Option<(String, String)> {
    let (name, digest) = image.split_once('@').map_or((image, None), |(n, d)| (n, Some(d)));
    let r = ImageRef::parse(name).ok()?;
    let version = digest.unwrap_or(&r.tag);

    Some((r.host.clone(), format!("https://{}/v2/{}/manifests/{version}", api_host(&r.host), r.repo)))
}

/// What the registry's last answer means.
fn verdict(status: StatusCode) -> PullCheck {
    match status {
        s if s.is_success() => PullCheck::Allowed,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => PullCheck::Refused(status.to_string()),
        // Gone, or hidden from this user: registries do not say which.
        StatusCode::NOT_FOUND => PullCheck::Unknown("the registry does not find it".to_owned()),
        s => PullCheck::Unknown(format!("the registry answered {s}")),
    }
}

pub(super) async fn check(image: &str, login: &RegistryLoginSecret) -> PullCheck {
    let Some((host, url)) = manifest(image) else {
        return PullCheck::Unknown("Forge cannot read its name".to_owned());
    };

    match ask(&host, &url, login).await {
        Ok(status) => verdict(status),
        Err((_, why)) => PullCheck::Unknown(why),
    }
}

/// Asks for the manifest at `url`, signed in the way the registry wants.
async fn ask(host: &str, url: &str, login: &RegistryLoginSecret) -> Result<StatusCode, Stop> {
    let (name, port) = name_port(api_host(host));
    let http = pinned(name, port).await?;
    let request = || http.head(url).header(ACCEPT, MANIFEST_TYPES);
    let status = |r: Result<Response, reqwest::Error>| r.map(|r| r.status()).map_err(|e| unreachable(host, &e));

    let first = request().send().await.map_err(|e| unreachable(host, &e))?;

    if first.status() != StatusCode::UNAUTHORIZED {
        return Ok(first.status());
    }

    let challenge = first.headers().get(WWW_AUTHENTICATE).and_then(|v| v.to_str().ok());

    let Some(realm) = challenge.and_then(token_url) else {
        return status(request().basic_auth(&login.username, Some(&login.secret)).send().await);
    };

    // The realm names the image, so a token service may refuse right here.
    let answer = ask_token(host, &realm, &login.username, &login.secret).await?;

    if !answer.status().is_success() {
        return Ok(answer.status());
    }

    let answer: Answer = answer.json().await.map_err(|e| unreachable(host, &e))?;

    let Some(token) = answer.token() else {
        return Err((RegistryCheckStatus::Error, format!("the token service of {host} gave no token")));
    };

    status(request().bearer_auth(token).send().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_is_asked_for_by_tag_or_digest() {
        let of = |image| manifest(image).unwrap();
        let ghcr = |v: &str| ("ghcr.io".to_owned(), format!("https://ghcr.io/v2/acme/api/manifests/{v}"));

        assert_eq!(of("ghcr.io/acme/api:1.2"), ghcr("1.2"));
        assert_eq!(of("ghcr.io/acme/api"), ghcr("latest"));
        assert_eq!(of("ghcr.io/acme/api:1.2@sha256:ab"), ghcr("sha256:ab"));
        assert_eq!(of("nginx:1.27").1, "https://registry-1.docker.io/v2/library/nginx/manifests/1.27");
        assert_eq!(manifest("ghcr.io/acme/api:bad tag"), None);
    }

    #[test]
    fn only_a_refusal_counts_against_the_credential() {
        assert_eq!(verdict(StatusCode::OK), PullCheck::Allowed);
        assert!(matches!(verdict(StatusCode::FORBIDDEN), PullCheck::Refused(_)));
        assert!(matches!(verdict(StatusCode::UNAUTHORIZED), PullCheck::Refused(_)));
        assert!(matches!(verdict(StatusCode::NOT_FOUND), PullCheck::Unknown(_)));
        assert!(matches!(verdict(StatusCode::BAD_GATEWAY), PullCheck::Unknown(_)));
    }

    #[test]
    fn a_token_has_either_name_or_both() {
        let token = |body| serde_json::from_str::<Answer>(body).unwrap().token();
        assert_eq!(token(r#"{"token":"a","expires_in":300}"#).as_deref(), Some("a"));
        assert_eq!(token(r#"{"access_token":"b"}"#).as_deref(), Some("b"));
        assert_eq!(token(r#"{"token":"a","access_token":"a"}"#).as_deref(), Some("a"));
        assert_eq!(token("{}"), None);
    }

    #[tokio::test]
    async fn an_inward_registry_is_never_asked() {
        let login = RegistryLoginSecret { username: "u".into(), secret: "secret-value".into() };
        let PullCheck::Unknown(why) = check("localhost:5000/app:1", &login).await else { panic!("asked") };
        assert!(why.contains("does not connect") && !why.contains("secret-value"), "{why}");
    }
}
