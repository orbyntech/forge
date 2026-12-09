//! The uploaded-certificate use cases: list, load, upload and delete. The
//! private key is sealed at upload (AAD bound to the certificate's id) and
//! never returned.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::ingress::certificate_aad;
use forge_core::model::{Site, TlsCertificate};
use forge_core::ports::{CertificateRepository, SiteRepository};
use forge_core::{CertificateId, Clock, DomainError, DomainResult, Principal, Timestamp, WorkspaceId};
use forge_secrets::Envelope;

use crate::certificates::parse;
use crate::error::{IngressError, IngressResult};

/// What an upload carries.
#[derive(Clone, Copy)]
pub struct Upload<'a> {
    pub name: &'a str,
    pub chain_pem: &'a str,
    pub key_pem: &'a str,
}

impl std::fmt::Debug for Upload<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upload").field("name", &self.name).field("key_pem", &"<redacted>").finish()
    }
}

/// Uploaded TLS certificates over their ports.
#[derive(Debug)]
pub struct Certificates {
    certs: Arc<dyn CertificateRepository>,
    sites: Arc<dyn SiteRepository>,
    clock: Arc<dyn Clock>,
    envelope: Envelope,
}

impl Certificates {
    /// The service over its ports; `envelope` seals the private keys.
    #[must_use]
    pub fn new(
        certs: Arc<dyn CertificateRepository>,
        sites: Arc<dyn SiteRepository>,
        clock: Arc<dyn Clock>,
        envelope: Envelope,
    ) -> Self {
        Self { certs, sites, clock, envelope }
    }

    /// The current time, for the expiry shown with each certificate.
    #[must_use]
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// Every site of every workspace, for the caller's visibility check.
    pub async fn sites(&self) -> DomainResult<Vec<Site>> {
        self.sites.list_sites().await
    }

    /// Per certificate id, the names of the `sites` that serve it.
    #[must_use]
    pub fn usage(sites: impl IntoIterator<Item = Site>) -> HashMap<String, Vec<String>> {
        let mut out: HashMap<String, Vec<String>> = HashMap::new();

        for s in sites {
            if s.config["spec"]["tls"] == "uploaded"
                && let Some(id) = s.config["spec"]["cert_id"].as_str()
            {
                out.entry(id.to_owned()).or_default().push(s.name.clone());
            }
        }

        out
    }

    /// The workspace's certificates.
    pub async fn list(&self, ws: WorkspaceId) -> DomainResult<Vec<TlsCertificate>> {
        self.certs.list_certificates(Some(ws)).await
    }

    /// A certificate of this workspace (for endpoint validation).
    pub async fn load(&self, ws: WorkspaceId, id: &str) -> IngressResult<TlsCertificate> {
        let id: CertificateId = id.parse().map_err(|_| IngressError::bad_request("invalid certificate id"))?;

        match self.certs.get_certificate(id).await? {
            Some(c) if c.workspace_id == ws => Ok(c),
            _ => Err(IngressError::bad_request("certificate not found")),
        }
    }

    /// Checks the chain and key, seals the key and stores the certificate.
    pub async fn upload(&self, ws: WorkspaceId, upload: Upload<'_>, by: Principal) -> IngressResult<TlsCertificate> {
        let name = upload.name.trim().to_owned();
        if name.is_empty() || name.len() > 100 {
            return Err(IngressError::bad_request("name: 1 to 100 characters"));
        }

        let now = self.clock.now();
        let p = parse(upload.chain_pem, upload.key_pem, now.0).map_err(IngressError::BadRequest)?;
        let id = CertificateId::new();
        let sealed_key =
            self.envelope.seal(upload.key_pem.as_bytes(), &certificate_aad(id)).map_err(DomainError::internal)?;
        let cert = TlsCertificate {
            id,
            workspace_id: ws,
            name,
            domains: p.domains,
            issuer: p.issuer,
            not_before: Timestamp(p.not_before),
            not_after: Timestamp(p.not_after),
            fingerprint: p.fingerprint,
            chain_pem: p.chain_pem,
            sealed_key,
            created_by: by,
            created_at: now,
            updated_at: now,
        };
        self.certs.put_certificate(&cert).await?;

        Ok(cert)
    }

    /// Deletes a certificate of this workspace that no endpoint serves.
    pub async fn delete(&self, ws: WorkspaceId, id: &str) -> IngressResult<TlsCertificate> {
        let cert = self.load(ws, id).await.map_err(|_| DomainError::NotFound("certificate not found".into()))?;

        if let Some(users) = Self::usage(self.sites.list_sites().await?).get(&cert.id.to_string()) {
            return Err(
                DomainError::Conflict(format!("used by {}; switch those endpoints first", users.join(", "))).into()
            );
        }

        self.certs.delete_certificate(cert.id).await?;

        Ok(cert)
    }
}
