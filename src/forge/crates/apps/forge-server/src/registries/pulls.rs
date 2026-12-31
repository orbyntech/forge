//! The second half of a registry check: whether the stored credential may
//! pull the images this workspace runs from that registry. Without it, a
//! token that signs in but may not read packages looks fine until a deploy.

use std::sync::Arc;
use std::time::Duration;

use forge_core::ports::ServiceRepository;
use forge_core::registries::{
    PullCheck, Registry, RegistryCheckStatus, RegistryLogin, RegistryLoginSecret, image_host,
};
use forge_core::stacks::StackRepository;
use forge_core::{DomainResult, WorkspaceId};

/// Images one check asks for, each from a repository of its own: a
/// credential may read one and not the other.
const MAX_IMAGES: usize = 3;
/// How long all of them may take together.
const DEADLINE: Duration = Duration::from_secs(30);

/// Where the images in use are read from.
#[derive(Debug, Clone)]
pub struct ImagesInUse {
    pub services: Arc<dyn ServiceRepository>,
    pub stacks: Arc<dyn StackRepository>,
}

/// `ghcr.io/acme/api:1.2@sha256:…` without its version.
fn repository(image: &str) -> &str {
    let name = image.split('@').next().unwrap_or(image);

    match name.rsplit_once(':') {
        Some((repo, tag)) if !tag.contains('/') => repo,
        _ => name,
    }
}

/// Adds the images of `host` whose repository is not in `out` yet.
fn pick(out: &mut Vec<String>, images: impl IntoIterator<Item = String>, host: &str) {
    for image in images {
        let new = !out.iter().any(|o| repository(o) == repository(&image));

        if out.len() < MAX_IMAGES && new && image_host(&image) == host {
            out.push(image);
        }
    }
}

impl ImagesInUse {
    /// Some images of `host` that services and stacks of `ws` use, those of
    /// the services changed last first.
    async fn of(&self, ws: WorkspaceId, host: &str) -> DomainResult<Vec<String>> {
        let mut services = self.services.list_services(None).await?;
        services.retain(|s| s.workspace_id == ws);
        services.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        let mut out = Vec::new();
        pick(&mut out, services.iter().filter_map(|s| s.spec["image"].as_str()).map(str::to_owned), host);

        for stack in self.stacks.list_stacks(None).await?.into_iter().filter(|s| s.workspace_id == ws) {
            if out.len() >= MAX_IMAGES {
                break;
            }

            for node in self.stacks.list_nodes(stack.id).await? {
                pick(&mut out, node.images.into_iter().flatten(), host);
            }
        }

        Ok(out)
    }

    /// What a check that signed in (`signed_in` says how) finds out about
    /// pulling with `login` from `r`.
    pub(super) async fn check(
        &self,
        by: &dyn RegistryLogin,
        r: &Registry,
        login: &RegistryLoginSecret,
        signed_in: &str,
    ) -> DomainResult<(RegistryCheckStatus, String)> {
        let images = self.of(r.workspace_id, &r.host).await?;
        let mut found = Vec::new();

        let all = async {
            for image in images {
                let answer = by.pull(&image, login).await;
                found.push((image, answer));
            }
        };

        // Out of time: what was found out until then counts.
        let _ = tokio::time::timeout(DEADLINE, all).await;

        Ok(summary(signed_in, &found))
    }
}

/// The outcome in one status and message. One image the credential may not
/// pull is enough to fail: a deploy of it would.
fn summary(signed_in: &str, found: &[(String, PullCheck)]) -> (RegistryCheckStatus, String) {
    let refused = found.iter().find_map(|(image, c)| match c {
        PullCheck::Refused(answer) => Some((image, answer)),
        _ => None,
    });

    if let Some((image, answer)) = refused {
        let message = format!("{signed_in}, but it may not pull {image} ({answer})");

        return (RegistryCheckStatus::Unauthorized, message);
    }

    let pulled: Vec<&str> =
        found.iter().filter(|(_, c)| *c == PullCheck::Allowed).map(|(image, _)| image.as_str()).collect();

    let pulling = if !pulled.is_empty() {
        format!("and it may pull {}", pulled.join(", "))
    } else if let Some((image, PullCheck::Unknown(why))) = found.first() {
        format!("pulling was not tested: {image}: {why}")
    } else {
        "pulling was not tested, because no service or stack uses an image from there yet".to_owned()
    };

    let link = if pulled.is_empty() { "; " } else { ", " };

    (RegistryCheckStatus::Ok, format!("{signed_in}{link}{pulling}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: &str = "ghcr.io accepted the credential";

    fn said(found: &[(&str, PullCheck)]) -> (RegistryCheckStatus, String) {
        let found: Vec<_> = found.iter().map(|(i, c)| ((*i).to_owned(), c.clone())).collect();

        summary(HELLO, &found)
    }

    #[test]
    fn a_credential_that_may_not_pull_is_refused() {
        let no = PullCheck::Refused("403 Forbidden".into());
        let (status, message) = said(&[("ghcr.io/acme/web:1", PullCheck::Allowed), ("ghcr.io/acme/api:1", no)]);
        assert_eq!(status, RegistryCheckStatus::Unauthorized);
        assert_eq!(message, "ghcr.io accepted the credential, but it may not pull ghcr.io/acme/api:1 (403 Forbidden)");
    }

    #[test]
    fn the_answer_says_whether_pulling_was_tested() {
        let gone = PullCheck::Unknown("the registry does not find it".into());
        let (status, message) =
            said(&[("ghcr.io/acme/web:1", PullCheck::Allowed), ("ghcr.io/acme/api:1", gone.clone())]);
        assert_eq!(status, RegistryCheckStatus::Ok);
        assert_eq!(message, "ghcr.io accepted the credential, and it may pull ghcr.io/acme/web:1");

        let (status, message) = said(&[("ghcr.io/acme/api:1", gone)]);
        assert_eq!(status, RegistryCheckStatus::Ok);
        assert!(message.ends_with("not tested: ghcr.io/acme/api:1: the registry does not find it"), "{message}");
        assert!(said(&[]).1.contains("pulling was not tested, because no service or stack"));
    }

    #[test]
    fn a_few_images_of_that_registry_are_enough() {
        let mut out = Vec::new();
        let images = [
            "ghcr.io/acme/api:1",
            "ghcr.io/acme/api:2@sha256:ab",
            "nginx:1.27",
            "ghcr.io/acme/web",
            "ghcr.io/acme/job:1",
            "ghcr.io/acme/more:1",
        ];
        pick(&mut out, images.map(str::to_owned), "ghcr.io");
        assert_eq!(out, ["ghcr.io/acme/api:1", "ghcr.io/acme/web", "ghcr.io/acme/job:1"]);
        assert_eq!(repository("registry.example.com:5000/app"), "registry.example.com:5000/app");
    }
}
