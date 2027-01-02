//! Container registries (D-158): stored with their secret sealed, and turned
//! into Docker's `X-Registry-Auth` for the image being pulled, pushed or
//! deployed. The credentials go into the transient signed command only,
//! never into a stored job payload, the audit log or an API response.

use std::sync::Arc;

use forge_catalog::swarm::RegistryAuth;
use forge_core::registries::{
    Registry, RegistryAccess, RegistryAuthHeader, RegistryCheck, RegistryCheckStatus, RegistryKind, RegistryLogin,
    RegistryLoginSecret, RegistryRepository, image_host, normalize_host,
};
use forge_core::{Clock, DomainError, DomainResult, Principal, RegistryId, WorkspaceId};
use forge_secrets::Envelope;

mod pulls;

pub use pulls::ImagesInUse;

/// What a registry is created or changed with.
#[derive(Debug, Clone)]
pub struct RegistryInput {
    pub name: String,
    pub kind: RegistryKind,
    pub host: String,
    pub username: String,
    /// Password or token; `None` on update keeps the current one (only
    /// while host, kind and user name stay the same).
    pub secret: Option<String>,
    /// Images may be pushed to it.
    pub allow_push: bool,
}

#[derive(Debug)]
pub struct RegistryService {
    pub repo: Arc<dyn RegistryRepository>,
    pub envelope: Envelope,
    pub clock: Arc<dyn Clock>,
    /// Signs in to a registry for `test`.
    pub login: Arc<dyn RegistryLogin>,
    /// The images `test` tries to pull.
    pub in_use: ImagesInUse,
    /// One sign-in check per registry per [`TEST_COOLDOWN`], in memory.
    pub test_cooldown: forge_identity::once_per_window::OncePerWindow,
}

/// The shortest time between two sign-in checks of one registry.
pub const TEST_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);

/// The secret is bound to the registry, its workspace and its host: a row
/// moved to another host (in the database) cannot open it.
fn aad(r: &Registry) -> String {
    format!("registry:{}:{}:{}", r.id, r.workspace_id, r.host)
}

fn invalid(m: &str) -> DomainError {
    DomainError::Invalid(m.into())
}

/// URL-safe base64 with padding, as Docker decodes `X-Registry-Auth`.
fn b64url_padded(data: &[u8]) -> String {
    let mut s = forge_secrets::crypto::b64url(data);

    while !s.len().is_multiple_of(4) {
        s.push('=');
    }

    s
}

fn check(input: &RegistryInput) -> DomainResult<String> {
    let name = input.name.trim();
    if name.is_empty() || name.len() > 100 || name.chars().any(char::is_control) {
        return Err(invalid("the name is 1 to 100 characters"));
    }

    if input.username.len() > 256 || input.username.chars().any(char::is_control) {
        return Err(invalid("the user name is at most 256 characters"));
    }

    if input.secret.as_ref().is_some_and(|s| s.is_empty() || s.len() > 8192 || s.contains('\0')) {
        return Err(invalid("the password or token is 1 to 8192 characters"));
    }

    let host = normalize_host(&input.host)?;
    if input.kind == RegistryKind::DockerHub && host != forge_core::registries::DOCKER_HUB {
        return Err(invalid("Docker Hub's host is docker.io"));
    }

    Ok(host)
}

impl RegistryService {
    pub async fn create(&self, ws: WorkspaceId, by: &Principal, input: RegistryInput) -> DomainResult<Registry> {
        let host = check(&input)?;
        let secret = input.secret.ok_or_else(|| invalid("a password or token is required"))?;
        let now = self.clock.now();
        let mut r = Registry {
            id: RegistryId::new(),
            workspace_id: ws,
            name: input.name.trim().to_owned(),
            kind: input.kind,
            host,
            username: input.username.trim().to_owned(),
            secret_sealed: String::new(),
            allow_push: input.allow_push,
            created_by: by.clone(),
            created_at: now,
            updated_at: now,
            last_status: None,
            last_checked: None,
        };
        r.secret_sealed = self.envelope.seal(secret.as_bytes(), &aad(&r)).map_err(DomainError::internal)?;
        self.repo.create_registry(&r).await?;

        Ok(r)
    }

    pub async fn update(&self, id: RegistryId, input: RegistryInput) -> DomainResult<Registry> {
        let mut r = self.get(id).await?;
        let host = check(&input)?;
        let username = input.username.trim().to_owned();

        // The stored secret only ever goes where it was entered for: a new
        // host, kind or user needs the secret again.
        let moved = host != r.host || input.kind != r.kind || username != r.username;

        let secret = match input.secret {
            Some(s) => s,
            None if moved => {
                return Err(invalid("enter the password or token again when the host, kind or user changes"));
            }
            None => {
                let raw = self.envelope.open(&r.secret_sealed, &aad(&r)).map_err(DomainError::internal)?;
                String::from_utf8(raw).map_err(DomainError::internal)?
            }
        };

        r.host = host;
        r.name = input.name.trim().to_owned();
        r.kind = input.kind;
        r.username = username;
        r.allow_push = input.allow_push;
        r.secret_sealed = self.envelope.seal(secret.as_bytes(), &aad(&r)).map_err(DomainError::internal)?;
        r.updated_at = self.clock.now();
        self.repo.update_registry(&r).await?;

        Ok(r)
    }

    /// Whether registry `id` may be checked now: the first check in
    /// [`TEST_COOLDOWN`]. Takes the slot when it answers yes.
    pub fn test_slot(&self, id: RegistryId) -> bool {
        self.test_cooldown.first(&id.to_string(), self.clock.now())
    }

    /// Signs in to registry `id` with its stored credential from the server,
    /// asks whether it may pull images in use from there (D-361), and records the outcome on the registry. The secret is opened for the
    /// check only and never returned.
    pub async fn test(&self, id: RegistryId) -> DomainResult<RegistryCheck> {
        let r = self.get(id).await?;
        let secret = self.envelope.open(&r.secret_sealed, &aad(&r)).map_err(DomainError::internal)?;
        let secret = String::from_utf8(secret).map_err(DomainError::internal)?;
        let (mut status, mut message) = self.login.login(&r.host, &r.username, &secret).await;

        if status == RegistryCheckStatus::Ok {
            let login = RegistryLoginSecret { username: r.username.clone(), secret };
            (status, message) = self.in_use.check(self.login.as_ref(), &r, &login, &message).await?;
        }

        let checked_at = self.clock.now();
        self.repo.record_registry_check(id, status, checked_at).await?;

        Ok(RegistryCheck { ok: status == RegistryCheckStatus::Ok, status, message, checked_at })
    }

    pub async fn delete(&self, id: RegistryId) -> DomainResult<()> {
        self.repo.delete_registry(id).await
    }

    /// The registry that serves `image` in workspace `ws`, if any.
    pub async fn for_image(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<Registry>> {
        self.repo.registry_by_host(ws, &image_host(image)).await
    }

    pub async fn get(&self, id: RegistryId) -> DomainResult<Registry> {
        self.repo.get_registry(id).await?.ok_or_else(|| DomainError::NotFound("registry not found".into()))
    }

    /// The `X-Registry-Auth` for `image` in workspace `ws`: the registry of
    /// the image's host, or `None` (public image, no registry in Forge).
    pub async fn auth_for(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<RegistryAuth>> {
        let Some(r) = self.for_image(ws, image).await? else { return Ok(None) };
        let secret = self.envelope.open(&r.secret_sealed, &aad(&r)).map_err(DomainError::internal)?;
        let secret = String::from_utf8(secret).map_err(DomainError::internal)?;
        let body = serde_json::json!({ "username": r.username, "password": secret, "serveraddress": r.host });

        Ok(Some(RegistryAuth(b64url_padded(body.to_string().as_bytes()))))
    }

    /// The user name and secret of the registry serving `image` in `ws`,
    /// for the server's own registry calls (`tag_watch`); `None` when none
    /// is stored. A credential: never logged.
    pub async fn basic_for(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<(String, String)>> {
        let Some(r) = self.for_image(ws, image).await? else { return Ok(None) };
        let secret = self.envelope.open(&r.secret_sealed, &aad(&r)).map_err(DomainError::internal)?;
        let secret = String::from_utf8(secret).map_err(DomainError::internal)?;

        Ok(Some((r.username, secret)))
    }
}

#[async_trait::async_trait]
impl RegistryAccess for RegistryService {
    async fn registry_for(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<Registry>> {
        self.for_image(ws, image).await
    }

    async fn auth_header(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<RegistryAuthHeader>> {
        Ok(self.auth_for(ws, image).await?.map(|a| RegistryAuthHeader(a.0)))
    }

    async fn login_for(&self, ws: WorkspaceId, image: &str) -> DomainResult<Option<RegistryLoginSecret>> {
        Ok(self.basic_for(ws, image).await?.map(|(username, secret)| RegistryLoginSecret { username, secret }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_is_padded_url_safe_base64() {
        assert_eq!(b64url_padded(b"a").len() % 4, 0);
        assert!(b64url_padded(&[0xfb, 0xff]).bytes().all(|b| b != b'+' && b != b'/'));
    }

    #[test]
    fn inputs_are_checked() {
        let base = RegistryInput {
            name: "GitHub".into(),
            kind: RegistryKind::Ghcr,
            host: "ghcr.io".into(),
            username: "bot".into(),
            secret: Some("t".into()),
            allow_push: false,
        };
        assert!(check(&base).is_ok());
        assert!(check(&RegistryInput { host: "ghcr.io/acme".into(), ..base.clone() }).is_err());
        assert!(check(&RegistryInput { kind: RegistryKind::DockerHub, ..base.clone() }).is_err());
        assert!(check(&RegistryInput { secret: Some(String::new()), ..base }).is_err());
    }
}
