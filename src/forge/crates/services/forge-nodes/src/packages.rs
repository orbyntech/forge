//! App Store packages on nodes: installs on many nodes and the actions on
//! one installation. Each runs as a `package.action` job, which the job
//! engine re-authorizes on every step. The handler authorizes each node
//! between the checks here (plan, then start), and audits.

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_catalog::apps::DOCKER_PACKAGE;
use forge_catalog::versions::upstream;
use forge_catalog::{Package, Validated};
use forge_core::model::{Installation, InstallationStatus, Job, NewJob, Server, UpdatePolicy};
use forge_core::ports::{InstallationRepository, ServerRepository};
use forge_core::tags::FactsRepository;
use forge_core::{AuthzContext, DomainError, EntityRef, InstallationId, Principal, ServerId};
use forge_jobs::JobEngine;
use serde::Serialize;
use serde_json::json;

use crate::error::{NodesError, NodesResult};
use crate::jobs::package::{self, busy_status};
use crate::package_versions::{Choice, Chosen, VersionCatalog, validated};

/// Who a package job runs as.
#[derive(Debug, Clone)]
pub struct RunAs {
    pub principal: Principal,
    pub context: AuthzContext,
}

/// An install started on one node.
#[derive(Debug, Serialize)]
pub struct Started {
    pub server_id: ServerId,
    pub installation: Installation,
    /// The exact build it installs, where one was chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    pub job: Job,
}

/// A node checked for an install, with what it already has.
#[derive(Debug)]
pub struct InstallTarget {
    pub server: Server,
    /// What this node installs: the channel, the exact build where one was
    /// chosen, and the parameters.
    pub validated: Validated,
    pub installed: Vec<Installation>,
}

/// The package use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Packages {
    pub servers: Arc<dyn ServerRepository>,
    pub installations: Arc<dyn InstallationRepository>,
    pub facts: Arc<dyn FactsRepository>,
    pub jobs: Arc<JobEngine>,
    /// Finds the exact build of a version on each node.
    pub versions: Arc<VersionCatalog>,
    pub clock: Arc<dyn forge_core::Clock>,
}

impl Packages {
    /// Checks an install request against the catalog and its node count.
    pub fn validate_install(
        package: &str,
        version: &str,
        params: &BTreeMap<String, String>,
        nodes: usize,
    ) -> NodesResult<(&'static Package, Choice)> {
        let pkg = forge_catalog::find(package)
            .ok_or_else(|| NodesError::bad_request(format!("unknown package `{package}`")))?;
        let choice = Choice::parse(pkg, version)?;

        // The parameters are the same on every channel.
        validated(pkg, &Chosen { channel: pkg.versions[0], build: None }, params)?;

        if nodes == 0 || nodes > 100 {
            return Err(NodesError::bad_request("choose between 1 and 100 nodes"));
        }

        Ok((pkg, choice))
    }

    /// Checks node `id` for the install: its OS, that it offers the chosen
    /// version, the packages it needs first, and no job of this package
    /// already running there.
    pub async fn check_target(
        &self,
        pkg: &'static Package,
        choice: &Choice,
        params: &BTreeMap<String, String>,
        id: ServerId,
    ) -> NodesResult<InstallTarget> {
        // Any failure to read the node answers 404, as it always has.
        let server = self.servers.get_server(id).await.map_err(|_| DomainError::NotFound("server not found".into()))?;

        if !pkg.os.contains(&server.os.as_str()) {
            return Err(NodesError::bad_request(format!(
                "{} does not support {} ({})",
                pkg.name, server.os, server.hostname
            )));
        }

        let installed = self.installations.list_installations(Some(id)).await?;
        let mut chosen = self.versions.resolve(pkg, choice, &server).await?;
        keep_version(pkg, choice, &mut chosen, &installed)?;
        let v = validated(pkg, &chosen, params)?;

        for dep in v.package.requires {
            let ours = installed.iter().any(|i| i.package == *dep && i.status == InstallationStatus::Installed);

            if !ours && !self.found_on_node(dep, id).await? {
                let dep_name = forge_catalog::find(dep).map_or(*dep, |p| p.name);

                return Err(DomainError::Conflict(format!(
                    "{} needs {dep_name} on {} first",
                    v.package.name, server.hostname
                ))
                .into());
            }
        }

        if let Some(busy) = installed
            .iter()
            .find(|i| i.package == v.package.id && i.version == v.version && i.status.as_str().ends_with("ing"))
        {
            return Err(DomainError::Conflict(format!(
                "{} is already {} on {}",
                v.package.name, busy.status, server.hostname
            ))
            .into());
        }

        Ok(InstallTarget { server, validated: v, installed })
    }

    /// Whether node `id` reports `package` although the App Store did not
    /// install it there. Only Docker Engine is reported.
    async fn found_on_node(&self, package: &str, id: ServerId) -> NodesResult<bool> {
        if package != DOCKER_PACKAGE {
            return Ok(false);
        }

        let facts = self.facts.facts_of(id).await?;

        Ok(facts.is_some_and(|(f, _)| f.get("docker_version").is_some_and(|v| !v.is_null())))
    }

    /// Records the install on one checked node as busy and submits its job.
    ///
    /// Not atomic: a failed submit leaves the installation marked busy
    /// until the next status check, as it always has.
    pub async fn start(&self, target: InstallTarget, who: &RunAs) -> NodesResult<Started> {
        let (v, now) = (&target.validated, self.clock.now());
        let server = target.server;

        // Only non-secret, validated parameters: packages generate their
        // passwords on the node.
        let params: BTreeMap<String, String> = v
            .package
            .params
            .iter()
            .map(|p| (p.key.to_owned(), v.env[&format!("FORGE_P_{}", p.key.to_ascii_uppercase())].clone()))
            .collect();
        let build = v.env.get("FORGE_PKG_BUILD").cloned();
        let mut inst =
            target.installed.into_iter().find(|i| i.package == v.package.id && i.version == v.version).unwrap_or_else(
                || Installation {
                    id: InstallationId::new(),
                    workspace_id: server.workspace_id,
                    server_id: server.id,
                    package: v.package.id.to_owned(),
                    version: v.version.to_owned(),
                    params: BTreeMap::new(),
                    status: InstallationStatus::Pending,
                    state: None,
                    observed_at: None,
                    env: BTreeMap::new(),
                    last_job_id: None,
                    last_error: None,
                    versions: None,
                    update_policy: UpdatePolicy::Notify,
                    created_at: now,
                    updated_at: now,
                },
            );
        inst.params = params;
        inst.status = busy_status("install");
        inst.updated_at = now;
        self.installations.put_installation(&inst).await?;
        let job = self.submit(&inst, "install", build.as_deref(), who.clone()).await?;

        Ok(Started { server_id: server.id, installation: inst, build, job })
    }

    /// Installation `id`, or a 404.
    pub async fn installation(&self, id: InstallationId) -> NodesResult<Installation> {
        let inst = self.installations.get_installation(id).await?;

        inst.ok_or_else(|| DomainError::NotFound("installation not found".into()).into())
    }

    /// Checks `action` on `inst` and says whether it only reads (a status
    /// check), which needs less than the actions that change the node.
    pub fn check_action(inst: &Installation, action: &str) -> NodesResult<bool> {
        if action == forge_catalog::ROLLBACK {
            return Err(NodesError::bad_request("use POST /installations/{id}/rollback to go back to a version"));
        }

        forge_catalog::validate(&inst.package, &inst.version, action, &inst.params).map_err(NodesError::BadRequest)?;

        if action == forge_catalog::AVAILABLE {
            return Err(NodesError::bad_request("use POST /packages/{id}/versions/refresh to list versions"));
        }

        if action == "upgrade" {
            return Err(NodesError::bad_request("use POST /installations/{id}/update to update a package"));
        }

        Ok(forge_catalog::READ_ONLY_ACTIONS.contains(&action))
    }

    /// Runs `action` on `inst`, refusing while another job runs on it.
    /// `read_only` is what [`Packages::check_action`] said.
    pub async fn run_action(&self, inst: &Installation, action: &str, read_only: bool, who: RunAs) -> NodesResult<Job> {
        if inst.status.as_str().ends_with("ing") && !read_only {
            return Err(
                DomainError::Conflict(format!("{} is {}; wait for it to finish", inst.package, inst.status)).into()
            );
        }

        // Show the action as in progress right away (the job confirms it). A
        // status check keeps the current status, e.g. `failed`.
        if !read_only {
            let mut busy = inst.clone();
            busy.status = busy_status(action);
            busy.updated_at = self.clock.now();
            self.installations.put_installation(&busy).await?;
        }

        self.submit(inst, action, None, who).await
    }

    /// Submits a `package.action` job for an installation as `who`
    /// (re-authorized by the job engine on every step). `build` pins the
    /// exact OS package build for install/upgrade.
    pub async fn submit(&self, i: &Installation, action: &str, build: Option<&str>, who: RunAs) -> NodesResult<Job> {
        let mut params = i.params.clone();

        if let Some(b) = build {
            params.insert(forge_catalog::BUILD_PARAM.to_owned(), b.to_owned());
        }

        let job = self
            .jobs
            .submit(NewJob {
                kind: package::KIND.into(),
                workspace_id: Some(i.workspace_id),
                resource: EntityRef::server(i.server_id),
                principal: who.principal,
                context: who.context,
                idempotency_key: None,
                payload: json!({
                    "server_id": i.server_id,
                    "installation_id": i.id,
                    "package": i.package,
                    "version": i.version,
                    "action": action,
                    "params": params,
                }),
                max_attempts: 2,
            })
            .await?;

        Ok(job)
    }
}

/// Installing again repairs an installation: it keeps the version that is
/// there. Another version is an update, which checks that it is newer.
fn keep_version(pkg: &Package, choice: &Choice, chosen: &mut Chosen, installed: &[Installation]) -> NodesResult<()> {
    let there = installed
        .iter()
        .filter(|i| i.package == pkg.id && i.version == chosen.channel && i.status == InstallationStatus::Installed)
        .find_map(|i| i.versions.as_ref())
        .map_or("", |v| v.installed.as_str());

    match (choice, &chosen.build) {
        (Choice::Channel(_), _) if !there.is_empty() => chosen.build = None,
        // The node offers a newer package of the version that is there.
        (Choice::Exact(_), Some(b)) if pkg.image.is_empty() && !there.is_empty() && upstream(b) == upstream(there) => {
            chosen.build = Some(there.to_owned());
        }
        (Choice::Exact(_), Some(b)) if !there.is_empty() && b != there => {
            return Err(DomainError::Conflict(format!(
                "{} {there} is installed there already; use Update to move it to a newer version",
                pkg.name
            ))
            .into());
        }
        _ => {}
    }

    Ok(())
}
