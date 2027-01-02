//! The certificates alert rules watch: uploaded ones, and those of Let's
//! Encrypt, one for each endpoint and edge it is served from.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use forge_core::alerts::RuleScope;
use forge_core::ingress::{CertificateState, parse_site_certificate_id, site_certificate_id, site_certificates};
use forge_core::ports::{CertificateRepository, InstallationRepository, ServerRepository, SiteRepository};
use forge_core::{DomainError, DomainResult, EntityKind, EntityRef, ServerId, Timestamp, WorkspaceId};

/// One certificate, whoever issued it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub resource: EntityRef,
    pub workspace: WorkspaceId,
    pub name: String,
    /// The edge that serves it (Let's Encrypt); an uploaded one goes to many.
    pub server: Option<ServerId>,
    /// When it ends; `None` when there is none on the edge yet.
    pub ends_at: Option<Timestamp>,
    pub state: CertificateState,
}

/// Every certificate over the ports it is read from.
#[derive(Debug, Clone)]
pub struct WatchedCertificates {
    pub uploaded: Arc<dyn CertificateRepository>,
    pub sites: Arc<dyn SiteRepository>,
    pub servers: Arc<dyn ServerRepository>,
}

fn state_at(state: CertificateState, ends_at: Option<Timestamp>, now: Timestamp) -> CertificateState {
    if ends_at.is_some_and(|t| t <= now) { CertificateState::Expired } else { state }
}

impl WatchedCertificates {
    /// The certificates of `ws` (`None`: of every workspace) at `now`.
    pub async fn list(&self, ws: Option<WorkspaceId>, now: Timestamp) -> DomainResult<Vec<Watched>> {
        let mut out: Vec<Watched> = self
            .uploaded
            .list_certificates(ws)
            .await?
            .into_iter()
            .map(|c| Watched {
                resource: EntityRef::new(EntityKind::Certificate, c.id),
                workspace: c.workspace_id,
                name: c.name,
                server: None,
                ends_at: Some(c.not_after),
                state: state_at(CertificateState::Ok, Some(c.not_after), now),
            })
            .collect();

        let sites = match ws {
            Some(ws) => self.sites.list_workspace_sites(ws).await?,
            None => self.sites.list_sites().await?,
        };

        let served: Vec<_> =
            sites.iter().flat_map(|s| site_certificates(s, now).into_iter().map(move |(e, c)| (s, e, c))).collect();

        if served.is_empty() {
            return Ok(out);
        }

        let nodes: HashMap<ServerId, String> = self
            .servers
            .list_servers(None)
            .await?
            .into_iter()
            .map(|s| (s.id, s.display_name.unwrap_or(s.hostname)))
            .collect();

        out.extend(served.into_iter().filter_map(|(site, edge, cert)| {
            // A node that was deleted serves nothing any more.
            let node = nodes.get(&edge)?;
            let ends_at = cert.ends_at();

            Some(Watched {
                resource: EntityRef::new(EntityKind::Certificate, site_certificate_id(&site.id, edge)),
                workspace: site.workspace_id,
                name: format!("{} on {node}", site.name),
                server: Some(edge),
                ends_at,
                state: state_at(cert.state(), ends_at, now),
            })
        }));

        Ok(out)
    }

    /// The name of certificate `id` for a message; `None` when it is gone.
    pub async fn name(&self, id: &str) -> DomainResult<Option<String>> {
        let Some((site, edge)) = parse_site_certificate_id(id) else {
            let Ok(id) = id.parse() else { return Ok(None) };
            return Ok(self.uploaded.get_certificate(id).await?.map(|c| c.name));
        };

        let Some(site) = self.sites.get_site(site).await? else { return Ok(None) };
        let node = self.servers.get_server(edge).await?;

        Ok(Some(format!("{} on {}", site.name, node.display_name.unwrap_or(node.hostname))))
    }
}

/// The installations or certificates a scope names must exist in the
/// workspace. Other scope kinds pass (the API checks nodes itself).
pub(crate) async fn check_scope_ids(
    installations: &dyn InstallationRepository,
    certificates: &WatchedCertificates,
    (workspace, now): (WorkspaceId, Timestamp),
    scope: &RuleScope,
) -> DomainResult<()> {
    let (what, ids, known): (&str, &Vec<String>, BTreeSet<String>) = match scope {
        RuleScope::Installations { ids } if !ids.is_empty() => {
            let known = installations
                .list_installations(None)
                .await?
                .into_iter()
                .filter(|i| i.workspace_id == workspace)
                .map(|i| i.id.to_string())
                .collect();
            ("installation", ids, known)
        }
        RuleScope::Certificates { ids } if !ids.is_empty() => {
            let known = certificates.list(Some(workspace), now).await?.into_iter().map(|c| c.resource.id).collect();
            ("certificate", ids, known)
        }
        _ => return Ok(()),
    };

    match ids.iter().find(|i| !known.contains(*i)) {
        Some(bad) => Err(DomainError::Invalid(format!("no {what} {bad} in this workspace"))),
        None => Ok(()),
    }
}
