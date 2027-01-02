//! The tags of a repository: every name from the registry's tag list and,
//! on Docker Hub, the push date and digest of the newest ones.

use forge_core::DomainResult;
use forge_core::package_versions::{ImageTag, ImageTagSource};
use forge_core::registries::{DOCKER_HUB, RegistryLoginSecret};
use reqwest::header::LINK;
use serde_json::Value;

use crate::client::{Credentials, send};
use crate::{ImageRef, Registry, RegistryError, registry_allowed};

/// Pages of one tag list Forge reads: a repository with more is cut there.
const MAX_PAGES: usize = 20;
/// Tags one page asks for.
const PAGE_SIZE: usize = 1000;
/// Tags one list keeps.
const MAX_TAGS: usize = 10_000;

/// The next page of a tag list, from a `Link` header: a path on the same
/// registry only, so a registry cannot send the token elsewhere.
fn next_page(origin: &str, link: &str) -> Option<String> {
    let (target, attrs) = link.trim().strip_prefix('<')?.split_once('>')?;

    if !attrs.contains("rel=\"next\"") {
        return None;
    }

    let next = if target.starts_with('/') && !target.starts_with("//") {
        format!("{origin}{target}")
    } else {
        target.to_owned()
    };

    next.starts_with(&format!("{origin}/v2/")).then_some(next)
}

/// Docker Hub's own answer about its newest tags.
fn hub_details(doc: &Value) -> Vec<ImageTag> {
    let text = |v: &Value| v.as_str().map(str::to_owned);

    doc["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some(ImageTag {
                name: text(&t["name"])?,
                digest: text(&t["digest"]),
                published_at: t["last_updated"].as_str().and_then(|d| d.get(..10)).map(str::to_owned),
            })
        })
        .collect()
}

impl Registry {
    /// Every tag name of `r`'s repository.
    async fn tag_names(&self, r: &ImageRef, creds: Option<&Credentials>) -> Result<Vec<String>, RegistryError> {
        let base = r.base();
        let origin = base.split("/v2/").next().unwrap_or(&base).to_owned();
        let mut url = format!("{base}/tags/list?n={PAGE_SIZE}");
        let mut names = Vec::new();

        for _ in 0..MAX_PAGES {
            let resp = send(&self.http, r, creds, |token| {
                let req = self.http.get(&url);

                match token {
                    Some(t) => req.bearer_auth(t),
                    None => req,
                }
            })
            .await?;

            if !resp.status().is_success() {
                let what = format!("the tags of {}", r.repo);

                return Err(RegistryError::Status { host: r.host.clone(), status: resp.status(), what });
            }

            let next = resp.headers().get(LINK).and_then(|v| v.to_str().ok()).and_then(|l| next_page(&origin, l));
            let doc: Value = resp.json().await.map_err(RegistryError::request(&r.host))?;
            names.extend(doc["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));

            match next {
                Some(n) if names.len() < MAX_TAGS => url = n,
                _ => break,
            }
        }

        names.truncate(MAX_TAGS);

        Ok(names)
    }

    /// Dates and digests of Docker Hub's 100 newest tags. Optional: the
    /// list works without them.
    async fn hub_newest(&self, r: &ImageRef) -> Vec<ImageTag> {
        let url = format!("https://hub.docker.com/v2/repositories/{}/tags?page_size=100", r.repo);

        let doc = match self.http.get(url).send().await.and_then(reqwest::Response::error_for_status) {
            Ok(resp) => resp.json::<Value>().await,
            Err(e) => Err(e),
        };

        match doc {
            Ok(d) => hub_details(&d),
            Err(e) => {
                tracing::debug!(error = %e, repo = r.repo, "Docker Hub gave no tag dates");

                Vec::new()
            }
        }
    }
}

#[async_trait::async_trait]
impl ImageTagSource for Registry {
    fn check(&self, image: &str, known: bool) -> DomainResult<()> {
        registry_allowed(&ImageRef::parse(image)?, known)?;

        Ok(())
    }

    async fn tags(&self, image: &str, login: Option<&RegistryLoginSecret>) -> DomainResult<Vec<ImageTag>> {
        let r = ImageRef::parse(image)?;
        let _slot = self.permits.acquire().await.map_err(|_| RegistryError::Closed)?;
        let creds = login.map(|l| (l.username.clone(), l.secret.clone()));
        let names = self.tag_names(&r, creds.as_ref()).await?;
        let newest = if r.host == DOCKER_HUB { self.hub_newest(&r).await } else { Vec::new() };
        let known: std::collections::HashMap<&str, &ImageTag> = newest.iter().map(|t| (t.name.as_str(), t)).collect();

        Ok(names
            .into_iter()
            .map(|name| match known.get(name.as_str()) {
                Some(t) => (*t).clone(),
                None => ImageTag { name, digest: None, published_at: None },
            })
            .collect())
    }

    async fn digest(&self, image: &str, login: Option<&RegistryLoginSecret>) -> DomainResult<String> {
        let r = ImageRef::parse(image)?;
        let creds = login.map(|l| (l.username.clone(), l.secret.clone()));

        Ok(Self::digest(self, &r, creds.as_ref()).await?)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_next_page_stays_on_the_registry() {
        let o = "https://registry.example.test";
        let next = |l| next_page(o, l);
        assert_eq!(
            next("</v2/app/tags/list?last=v9&n=1000>; rel=\"next\"").as_deref(),
            Some("https://registry.example.test/v2/app/tags/list?last=v9&n=1000")
        );
        assert_eq!(next("<https://attacker.example.test/v2/app/tags/list>; rel=\"next\""), None);
        assert_eq!(next("<//attacker.example.test/v2/>; rel=\"next\""), None);
        assert_eq!(next("</v2/app/tags/list>; rel=\"prev\""), None);
    }

    #[test]
    fn docker_hub_adds_dates_and_digests() {
        let doc = json!({ "results": [
            { "name": "1.1.0", "digest": "sha256:ab", "last_updated": "2026-12-18T23:08:51.698744Z" },
            { "name": "old", "last_updated": null },
        ]});
        let tags = hub_details(&doc);
        assert_eq!(tags[0].published_at.as_deref(), Some("2026-12-18"));
        assert_eq!(tags[0].digest.as_deref(), Some("sha256:ab"));
        assert_eq!((tags[1].published_at.as_deref(), tags[1].digest.as_deref()), (None, None));
    }
}
