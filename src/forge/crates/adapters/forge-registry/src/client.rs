//! The registry client: tag digests and tag lists, with a bound on lookups
//! in flight.

use std::time::Duration;

use reqwest::{RequestBuilder, Response, StatusCode};

use crate::token::{realm_trusted, token_url};
use crate::{ImageRef, RegistryError};

/// Media types a tag may resolve to; the digest is the one Docker records
/// for a pull by tag.
pub const MANIFEST_TYPES: &str = "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, \
     application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";

/// A registry's user name and secret.
pub type Credentials = (String, String);

/// Sends `request` (built with or without a bearer token), signing in the
/// way the registry of `r` asks for when it answers 401. `creds` is never
/// logged.
pub(crate) async fn send(
    http: &reqwest::Client,
    r: &ImageRef,
    creds: Option<&Credentials>,
    request: impl Fn(Option<&str>) -> RequestBuilder,
) -> Result<Response, RegistryError> {
    let resp = request(None).send().await.map_err(RegistryError::request(&r.host))?;

    if resp.status() != StatusCode::UNAUTHORIZED {
        return Ok(resp);
    }

    let challenge = resp
        .headers()
        .get(reqwest::header::WWW_AUTHENTICATE)
        .and_then(|v| v.to_str().ok())
        .and_then(token_url)
        .ok_or_else(|| RegistryError::Challenge(r.host.clone()))?;
    let mut req = http.get(&challenge);

    // A realm on another host is asked anonymously: the credential
    // belongs to the registry, not to whoever it names.
    if let Some((user, secret)) = creds.filter(|_| realm_trusted(r, &challenge)) {
        req = req.basic_auth(user, Some(secret));
    }

    let t: serde_json::Value = req
        .send()
        .await
        .and_then(Response::error_for_status)
        .map_err(RegistryError::token(&r.host))?
        .json()
        .await
        .map_err(RegistryError::token(&r.host))?;
    let token = t["token"].as_str().or_else(|| t["access_token"].as_str()).unwrap_or("").to_owned();

    request(Some(&token)).send().await.map_err(RegistryError::request(&r.host))
}

/// The digest `r`'s tag points at now. `creds` is the stored registry's
/// user name and secret (never logged).
pub async fn remote_digest(
    http: &reqwest::Client,
    r: &ImageRef,
    creds: Option<&Credentials>,
) -> Result<String, RegistryError> {
    let url = format!("{}/manifests/{}", r.base(), r.tag);
    let resp = send(http, r, creds, |token| {
        let req = http.head(&url).header(reqwest::header::ACCEPT, MANIFEST_TYPES);

        match token {
            Some(t) => req.bearer_auth(t),
            None => req,
        }
    })
    .await?;

    if !resp.status().is_success() {
        let what = format!("{}:{}", r.repo, r.tag);

        return Err(RegistryError::Status { host: r.host.clone(), status: resp.status(), what });
    }

    resp.headers()
        .get("docker-content-digest")
        .and_then(|v| v.to_str().ok())
        .filter(|d| d.starts_with("sha256:"))
        .map(str::to_owned)
        .ok_or_else(|| RegistryError::NoDigest { host: r.host.clone(), what: format!("{}:{}", r.repo, r.tag) })
}

/// Registry lookups at the same time across everything that shares a client.
const REGISTRY_CONCURRENCY: usize = 6;

/// The registry client, with a bound on lookups in flight.
#[derive(Debug)]
pub struct Registry {
    pub(crate) http: reqwest::Client,
    pub(crate) permits: tokio::sync::Semaphore,
}

impl Registry {
    /// A client that speaks HTTPS only.
    pub fn new() -> reqwest::Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::limited(3))
            .https_only(true)
            .build()?;

        Ok(Self { http, permits: tokio::sync::Semaphore::new(REGISTRY_CONCURRENCY) })
    }

    /// The digest `r`'s tag points at now; waits for a free lookup slot.
    pub async fn digest(&self, r: &ImageRef, creds: Option<&Credentials>) -> Result<String, RegistryError> {
        let _slot = self.permits.acquire().await.map_err(|_| RegistryError::Closed)?;

        remote_digest(&self.http, r, creds).await
    }
}
