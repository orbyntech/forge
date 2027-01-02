//! Resolves the ancestry of any resource from the registry tables.

use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use forge_core::ports::{
    CertificateRepository, ClusterRepository, InstallationRepository, JobRepository, ProjectRepository,
    ResourceResolver, ServerRepository, ServiceRepository, SiteRepository, TenancyRepository,
};
use forge_core::*;

use crate::Store;

fn parse_id<T: std::str::FromStr>(e: &EntityRef) -> DomainResult<T> {
    e.id.parse().map_err(|_| DomainError::Invalid(format!("bad id in {e}")))
}

impl Store {
    async fn workspace_chain(&self, workspace: WorkspaceId) -> DomainResult<Vec<EntityRef>> {
        // Validate existence so that a forged id cannot borrow a scope.
        self.get_workspace(workspace).await?;
        Ok(vec![EntityRef::new(EntityKind::Workspace, workspace)])
    }

    /// Environment → (project →) workspace. An environment's project is an
    /// authorization parent (D-102): a binding on the group covers its
    /// environments. Its cluster is placement, not a parent (D-056).
    async fn environment_chain(&self, id: EnvironmentId) -> DomainResult<Vec<EntityRef>> {
        let e = self.get_environment(id).await?;
        let mut chain = vec![EntityRef::new(EntityKind::Environment, e.id)];

        if let Some(g) = e.project_id {
            chain.push(EntityRef::new(EntityKind::Project, g));
        }

        chain.extend(self.workspace_chain(e.workspace_id).await?);

        Ok(chain)
    }

    async fn server_chain(&self, id: ServerId) -> DomainResult<Vec<EntityRef>> {
        let s = self.get_server(id).await?;
        let mut chain = vec![EntityRef::new(EntityKind::Server, s.id)];

        match s.environment_id {
            Some(env) => chain.extend(self.environment_chain(env).await?),
            None => chain.extend(self.workspace_chain(s.workspace_id).await?),
        }

        Ok(chain)
    }

    /// The entity itself followed by its ancestors.
    async fn chain(&self, e: &EntityRef) -> DomainResult<Vec<EntityRef>> {
        match e.kind {
            EntityKind::Platform | EntityKind::Plugin | EntityKind::User => Ok(vec![e.clone()]),
            EntityKind::Workspace => self.workspace_chain(parse_id(e)?).await,
            EntityKind::Tenant => {
                let t = self.get_tenant(parse_id(e)?).await?;
                Ok(vec![e.clone(), EntityRef::new(EntityKind::Workspace, t.workspace_id)])
            }
            EntityKind::Environment => self.environment_chain(parse_id(e)?).await,
            EntityKind::Server => self.server_chain(parse_id(e)?).await,
            EntityKind::Service => {
                let app = self
                    .get_service(parse_id(e)?)
                    .await?
                    .ok_or_else(|| DomainError::NotFound(format!("service {}", e.id)))?;
                let mut chain = vec![e.clone()];
                chain.extend(self.environment_chain(app.environment_id).await?);
                Ok(chain)
            }
            EntityKind::Cluster => {
                let c = self.get_cluster(parse_id(e)?).await?;
                Ok(vec![e.clone(), EntityRef::new(EntityKind::Workspace, c.workspace_id)])
            }
            EntityKind::Project => {
                let g = self.get_project(parse_id(e)?).await?;
                Ok(vec![e.clone(), EntityRef::new(EntityKind::Workspace, g.workspace_id)])
            }
            // Alarm resources (D-118): an installation sits on its node, an
            // ingress certificate in its workspace.
            EntityKind::Installation => {
                let i = self
                    .get_installation(parse_id(e)?)
                    .await?
                    .ok_or_else(|| DomainError::NotFound(format!("installation {}", e.id)))?;
                let mut chain = vec![e.clone()];
                chain.extend(self.server_chain(i.server_id).await?);
                Ok(chain)
            }
            // Let's Encrypt: named by its endpoint and edge.
            EntityKind::Certificate if e.id.contains('@') => {
                let (site, _) = forge_core::ingress::parse_site_certificate_id(&e.id)
                    .ok_or_else(|| DomainError::Invalid(format!("bad id in {e}")))?;
                let site =
                    self.get_site(site).await?.ok_or_else(|| DomainError::NotFound(format!("certificate {}", e.id)))?;
                Ok(vec![e.clone(), EntityRef::new(EntityKind::Workspace, site.workspace_id)])
            }
            EntityKind::Certificate => {
                let c = self
                    .get_certificate(parse_id(e)?)
                    .await?
                    .ok_or_else(|| DomainError::NotFound(format!("certificate {}", e.id)))?;
                Ok(vec![e.clone(), EntityRef::new(EntityKind::Workspace, c.workspace_id)])
            }
            EntityKind::AuditLog => {
                if e.id == "platform" {
                    Ok(vec![e.clone()])
                } else {
                    let mut chain = vec![e.clone()];
                    chain.extend(self.workspace_chain(parse_id(e)?).await?);
                    Ok(chain)
                }
            }
            EntityKind::Job => {
                let job = self.get_job(parse_id(e)?).await?;
                let mut chain = vec![e.clone()];

                if job.resource.kind != EntityKind::Job {
                    chain.extend(Box::pin(self.chain(&job.resource)).await?);
                }

                Ok(chain)
            }
        }
    }
}

#[async_trait]
impl ResourceResolver for Store {
    async fn resolve(&self, entity: &EntityRef) -> DomainResult<ResourceRef> {
        let mut chain = self.chain(entity).await?;
        let first = chain.remove(0);
        let servers: Vec<EntityRef> =
            std::iter::once(&first).chain(chain.iter()).filter(|e| e.kind == EntityKind::Server).cloned().collect();
        let mut resource = ResourceRef::new(first, chain);

        // A node in a cluster has a second parent: server → cluster → workspace.
        for server in servers {
            let s = self.get_server(parse_id(&server)?).await?;
            if let Some(cluster) = s.cluster_id {
                resource.add_chain(&[
                    server,
                    EntityRef::new(EntityKind::Cluster, cluster),
                    EntityRef::new(EntityKind::Workspace, s.workspace_id),
                ]);
            }
        }

        Ok(resource)
    }

    /// Batches of only servers and of only jobs share their lookups (see
    /// `resolve_servers` and `resolve_jobs`); any other batch is resolved
    /// one entity at a time.
    async fn resolve_many(&self, entities: &[EntityRef]) -> Vec<DomainResult<ResourceRef>> {
        let all = |kind: EntityKind| entities.len() > 1 && entities.iter().all(|e| e.kind == kind);

        if all(EntityKind::Server) {
            return self.resolve_servers(entities).await;
        }

        if all(EntityKind::Job) {
            return self.resolve_jobs(entities).await;
        }

        let mut out = Vec::with_capacity(entities.len());

        for e in entities {
            out.push(self.resolve(e).await);
        }

        out
    }
}

/// The error of a batch lookup for one row (errors are not `Clone`).
fn copy_error(e: &DomainError) -> DomainError {
    match e {
        DomainError::NotFound(m) => DomainError::NotFound(m.clone()),
        DomainError::Invalid(m) => DomainError::Invalid(m.clone()),
        other => DomainError::internal(other),
    }
}

/// `job` below its already resolved `parent`: the same graph
/// [`Store::resolve`] builds from the job's chain.
fn below(job: &EntityRef, parent: &ResourceRef) -> ResourceRef {
    let nearest = parent.entity.clone();
    let mut ancestors = vec![nearest.clone()];
    ancestors.extend(parent.ancestors.iter().cloned());
    let mut parents = vec![(job.clone(), vec![nearest])];
    parents.extend(parent.parents.iter().cloned());

    ResourceRef { entity: job.clone(), ancestors, parents }
}

impl Store {
    /// Servers in one pass: one query for the server rows, and each
    /// environment / workspace chain looked up once (list endpoints authorize
    /// every server; this turns ~4 queries per server into a handful).
    async fn resolve_servers(&self, entities: &[EntityRef]) -> Vec<DomainResult<ResourceRef>> {
        let rows: HashMap<String, forge_core::model::Server> = match self.list_servers(None).await {
            Ok(list) => list.into_iter().map(|s| (s.id.to_string(), s)).collect(),
            Err(e) => return entities.iter().map(|_| Err(DomainError::internal(&e))).collect(),
        };

        let mut ns_memo: HashMap<EnvironmentId, Option<Vec<EntityRef>>> = HashMap::new();
        let mut ws_memo: HashMap<WorkspaceId, Option<Vec<EntityRef>>> = HashMap::new();
        let mut out = Vec::with_capacity(entities.len());

        for e in entities {
            let Some(s) = rows.get(&e.id) else {
                out.push(Err(DomainError::NotFound(format!("server {}", e.id))));
                continue;
            };

            let parent = match s.environment_id {
                Some(ns) => match ns_memo.get(&ns) {
                    Some(c) => c.clone(),
                    None => {
                        let c = self.environment_chain(ns).await.ok();
                        ns_memo.insert(ns, c.clone());
                        c
                    }
                },
                None => match ws_memo.get(&s.workspace_id) {
                    Some(c) => c.clone(),
                    None => {
                        let c = self.workspace_chain(s.workspace_id).await.ok();
                        ws_memo.insert(s.workspace_id, c.clone());
                        c
                    }
                },
            };

            let Some(parent) = parent else {
                out.push(Err(DomainError::NotFound(format!("ancestry of server {}", e.id))));
                continue;
            };

            let server = EntityRef::new(EntityKind::Server, s.id);
            let mut resource = ResourceRef::new(server.clone(), parent);

            if let Some(cluster) = s.cluster_id {
                resource.add_chain(&[
                    server,
                    EntityRef::new(EntityKind::Cluster, cluster),
                    EntityRef::new(EntityKind::Workspace, s.workspace_id),
                ]);
            }

            out.push(Ok(resource));
        }

        out
    }

    /// Jobs in one pass: one query for what each job acts on, and each of
    /// those resources resolved once. A job whose resource does not resolve
    /// fails: the workspace stored with a job is never used instead.
    async fn resolve_jobs(&self, entities: &[EntityRef]) -> Vec<DomainResult<ResourceRef>> {
        let ids: Vec<JobId> = entities.iter().filter_map(|e| parse_id(e).ok()).collect();

        let stored = match self.job_resources(&ids).await {
            Ok(stored) => stored,
            Err(e) => return entities.iter().map(|_| Err(DomainError::internal(&e))).collect(),
        };

        let targets: Vec<DomainResult<EntityRef>> = entities
            .iter()
            .map(|e| {
                let id: JobId = parse_id(e)?;
                let resource = stored.get(&id).ok_or_else(|| DomainError::NotFound(format!("job {id}")))?;

                resource.parse().map_err(DomainError::Internal)
            })
            .collect();
        let parents = self.resolve_job_targets(&targets).await;

        entities
            .iter()
            .zip(targets)
            .map(|(job, target)| {
                let target = target?;

                // A job on another job has no ancestors, as in `chain`.
                if target.kind == EntityKind::Job {
                    return Ok(ResourceRef::new(job.clone(), Vec::new()));
                }

                match parents.get(&target) {
                    Some(Ok(parent)) => Ok(below(job, parent)),
                    Some(Err(e)) => Err(copy_error(e)),
                    None => Err(DomainError::NotFound(format!("ancestry of {job}"))),
                }
            })
            .collect()
    }

    /// Each distinct resource of a batch of jobs, resolved once.
    async fn resolve_job_targets(
        &self,
        targets: &[DomainResult<EntityRef>],
    ) -> HashMap<EntityRef, DomainResult<ResourceRef>> {
        let distinct: HashSet<&EntityRef> = targets.iter().flatten().filter(|t| t.kind != EntityKind::Job).collect();
        let (servers, others): (Vec<EntityRef>, Vec<EntityRef>) =
            distinct.into_iter().cloned().partition(|t| t.kind == EntityKind::Server);
        let mut out: HashMap<EntityRef, DomainResult<ResourceRef>> = HashMap::new();

        let resolved = self.resolve_many(&servers).await;
        out.extend(servers.into_iter().zip(resolved));

        for other in others {
            let resolved = self.resolve(&other).await;
            out.insert(other, resolved);
        }

        out
    }
}
