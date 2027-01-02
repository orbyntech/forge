//! Earlier approvals of a service's privileged settings (issue #83, D-193).
//!
//! A deploy whose privileged settings (host mounts outside the service's
//! folder and approved roots, added capabilities, devices, sysctls) an
//! administrator approved with MFA is recorded per node, with a fingerprint
//! of the whole definition except the image tag. A later deploy through a
//! webhook or a watched tag, whose caller can never have MFA, may reuse that
//! approval only while the definition still has that fingerprint: the same
//! image repository, every other field and variable unchanged. Its job then
//! runs with the approving deploy's principal and context, as the service
//! reconciler already does for restarts (D-177). Any other change voids the
//! approval, so the next deploy needs MFA again.
//!
//! While the server does not require MFA, every session may approve. Such an
//! approval counts only for as long: once MFA is required, a second factor
//! must have been verified for it (D-302). An operator may also let approvals
//! expire for webhooks and tag watches (`[security] privileged_approval_days`,
//! D-306).

use std::time::Duration;

use forge_core::model::{Job, JobStatus, Service};
use forge_core::ports::{JobRepository, SettingsRepository};
use forge_core::{AuthzContext, DomainError, DomainResult, JobId, Principal, ServerId, ServiceId, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::service_jobs::APP_ACTION_KIND;

/// Settings key prefix: `service.privileged_approval.<service>.<node>` holds
/// a [`Record`].
const KEY_PREFIX: &str = forge_core::datastore::PRIVILEGED_APPROVAL_PREFIX;

fn key(service: ServiceId, server: ServerId) -> String {
    format!("{KEY_PREFIX}{service}.{server}")
}

/// What showed that the approver had passed MFA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalProof {
    /// The session verified a second factor.
    Factor,
    /// An elevated API key or service-account token, which the operator
    /// allows in place of one (D-097). No person confirmed anything.
    ElevatedToken,
}

/// Which approvals count now.
#[derive(Debug, Clone, Copy)]
pub struct ApprovalRules {
    /// The server requires MFA: an approval needs [`Record::verified`].
    pub mfa_required: bool,
    /// How long one counts; `None`: no limit.
    pub max_age: Option<Duration>,
    pub now: Timestamp,
}

/// One node's recorded approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Record {
    /// The approving deploy job.
    #[schemars(with = "String")]
    pub job: JobId,
    /// [`fingerprint`] of the definition that was approved.
    pub fingerprint: String,
    /// Who approved it (with MFA).
    #[schemars(with = "String")]
    pub by: Principal,
    #[schemars(with = "i64")]
    pub at: Timestamp,
    /// A second factor was verified, or the token was one the operator
    /// allows in its place. Approvals from before this was recorded: no.
    #[serde(default)]
    pub verified: bool,
    /// What `verified` rests on. `null` when it is `false`, and for
    /// approvals from before this was recorded.
    #[serde(default)]
    pub proof: Option<ApprovalProof>,
}

impl Record {
    /// Whether it still counts under `rules`.
    fn counts(&self, rules: &ApprovalRules) -> bool {
        (self.verified || !rules.mfa_required) && self.expires_at(rules).is_none_or(|t| rules.now < t)
    }

    fn expires_at(&self, rules: &ApprovalRules) -> Option<Timestamp> {
        rules.max_age.map(|age| self.at.plus(age))
    }
}

/// Who approves a deploy's privileged settings now.
#[derive(Debug, Clone)]
pub struct Approver {
    pub principal: Principal,
    /// See [`Record::verified`].
    pub verified: bool,
    /// See [`Record::proof`].
    pub proof: Option<ApprovalProof>,
    /// When they approved: a move to another node keeps the first time.
    pub at: Timestamp,
}

/// A node's approval, as `GET /services/{id}/privileged-approvals` lists it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct NodeApproval {
    #[schemars(with = "String")]
    pub server_id: ServerId,
    #[serde(flatten)]
    pub record: Record,
    /// The approval still counts and the definition still matches: a webhook
    /// or watched tag may deploy.
    pub current: bool,
    /// When it stops counting for webhooks and tag watches, epoch ms
    /// (`null`: the server sets no limit).
    #[schemars(with = "Option<i64>")]
    pub expires_at: Option<Timestamp>,
}

/// Who answers for a deploy's privileged settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// The approving deploy job.
    pub job: JobId,
    pub principal: Principal,
    pub context: AuthzContext,
    pub record: Record,
}

/// `image` without its tag or digest: the repository stays in the
/// fingerprint, so a delivery cannot point the service at another image.
fn repository(image: &str) -> &str {
    let base = image.split_once('@').map_or(image, |(b, _)| b);

    match base.rsplit_once(':') {
        Some((r, t)) if !t.contains('/') => r,
        _ => base,
    }
}

/// The definition of `app` without the image tag, hashed: runtime, every
/// spec field (image repository included) and every variable (sealed ones
/// by their sealed value).
#[must_use]
pub fn fingerprint(app: &Service) -> String {
    let mut spec = app.spec.clone();

    if let Some(image) = spec.get("image").and_then(Value::as_str).map(str::to_owned) {
        spec["image"] = Value::String(repository(&image).to_owned());
    }

    let env: Vec<Value> = app.env.iter().map(|e| json!([e.key, e.secret, e.value, e.sealed])).collect();
    let doc = json!({ "runtime": app.runtime, "spec": canonical(&spec), "env": env });

    forge_secrets::crypto::sha256_hex(doc.to_string().as_bytes())
}

/// `v` with object keys sorted, so the hash does not depend on key order.
fn canonical(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let sorted: std::collections::BTreeMap<&String, Value> = m.iter().map(|(k, x)| (k, canonical(x))).collect();
            json!(sorted)
        }
        Value::Array(a) => Value::Array(a.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// Records `job` as the approval of `app`'s privileged settings on
/// `server`, by `by`. Called after a deploy whose submitter held
/// `stack.privileged` and passed the MFA policy.
pub async fn record(
    settings: &dyn SettingsRepository,
    app: &Service,
    server: ServerId,
    job: JobId,
    by: Approver,
    now: Timestamp,
) -> DomainResult<()> {
    let Approver { principal, verified, proof, at } = by;
    let r = Record { job, fingerprint: fingerprint(app), by: principal, at, verified, proof };
    let v = serde_json::to_string(&r).map_err(DomainError::internal)?;

    settings.put_setting(&key(app.id, server), &v, now).await
}

/// Forgets the approvals of `service` (it was deleted).
pub async fn forget(settings: &dyn SettingsRepository, service: ServiceId) -> DomainResult<()> {
    let prefix = format!("{KEY_PREFIX}{service}.");

    for (k, _) in settings.all_settings().await?.into_iter().filter(|(k, _)| k.starts_with(&prefix)) {
        settings.delete_setting(&k).await?;
    }

    Ok(())
}

/// Every node's approval of `app`, and whether it still matches.
pub async fn list(
    settings: &dyn SettingsRepository,
    app: &Service,
    rules: &ApprovalRules,
) -> DomainResult<Vec<NodeApproval>> {
    let prefix = format!("{KEY_PREFIX}{}.", app.id);
    let now = fingerprint(app);
    let mut out = Vec::new();

    for (k, v) in settings.all_settings().await?.into_iter().filter(|(k, _)| k.starts_with(&prefix)) {
        // A row this module did not write is skipped, not an error.
        let (Some(server), Ok(record)) =
            (k[prefix.len()..].parse::<ServerId>().ok(), serde_json::from_str::<Record>(&v))
        else {
            continue;
        };

        out.push(NodeApproval {
            server_id: server,
            current: record.fingerprint == now && record.counts(rules),
            expires_at: record.expires_at(rules),
            record,
        });
    }

    Ok(out)
}

/// The recorded approval for `app` on `server` when the definition still
/// has the approved fingerprint and the approving job covers every one of
/// `needed`; `None` otherwise, or when it does not count under `rules`.
pub async fn covering(
    settings: &dyn SettingsRepository,
    jobs: &dyn JobRepository,
    app: &Service,
    server: ServerId,
    needed: &[String],
    rules: &ApprovalRules,
) -> DomainResult<Option<Approval>> {
    let Some(v) = settings.get_setting(&key(app.id, server)).await? else { return Ok(None) };

    // A value this module did not write is no approval.
    let Ok(r) = serde_json::from_str::<Record>(&v) else { return Ok(None) };

    if r.fingerprint != fingerprint(app) || !r.counts(rules) {
        return Ok(None);
    }

    // The job may have been pruned since: then there is nothing to reuse.
    let Ok(job) = jobs.get_job(r.job).await else { return Ok(None) };

    Ok(covers(&job, app.id, server, needed).then(|| Approval {
        job: job.id,
        principal: job.principal.clone(),
        context: job.context,
        record: r,
    }))
}

/// Whether `job` is a succeeded, MFA-approved deploy of `service` on
/// `server` whose privileged settings include all of `needed`. A deploy
/// that failed or is still running approves nothing.
fn covers(job: &Job, service: ServiceId, server: ServerId, needed: &[String]) -> bool {
    let p = &job.payload;
    let approved: Vec<&str> =
        p["privileged_mounts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();

    let here = server.to_string();

    let deployed_here = match job.kind.as_str() {
        APP_ACTION_KIND => p["action"] == "deploy" && p["server_id"] == here,
        // A rollout deploys to all its nodes.
        crate::deploy::ROLLOUT_KIND => p["server_ids"].as_array().is_some_and(|nodes| nodes.iter().any(|n| *n == here)),
        _ => false,
    };

    deployed_here
        && job.status == JobStatus::Succeeded
        && job.context.mfa
        && p["service_id"] == service.to_string()
        && needed.iter().all(|n| approved.contains(&n.as_str()))
}

#[cfg(test)]
mod tests {
    use forge_core::model::JobStatus;
    use forge_core::{EntityKind, EntityRef, UserId};
    use serde_json::json;

    use super::*;

    fn job(service: ServiceId, server: ServerId, mfa: bool, mounts: &[&str]) -> Job {
        Job {
            id: JobId::new(),
            kind: APP_ACTION_KIND.into(),
            workspace_id: None,
            resource: EntityRef::new(EntityKind::Service, service),
            principal: Principal::User(UserId::new()),
            context: AuthzContext { mfa },
            idempotency_key: None,
            payload: json!({
                "service_id": service, "server_id": server, "action": "deploy", "privileged_mounts": mounts,
            }),
            state: json!({}),
            status: JobStatus::Succeeded,
            current_step: 2,
            attempts: 1,
            max_attempts: 2,
            next_run_at: Timestamp(0),
            lease_owner: None,
            lease_expires_at: None,
            lease_token: 0,
            last_error: None,
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        }
    }

    #[test]
    fn only_an_mfa_deploy_with_the_same_settings_covers() {
        let (svc, node) = (ServiceId::new(), ServerId::new());
        let certs = "/etc/letsencrypt:/certs:ro".to_owned();
        let data = "/home/app/data:/data".to_owned();
        let approved = job(svc, node, true, &[&certs, &data]);

        assert!(covers(&approved, svc, node, std::slice::from_ref(&certs)), "a subset is covered");
        assert!(covers(&approved, svc, node, &[certs.clone(), data.clone()]));
        assert!(!covers(&approved, svc, node, &["/srv/other:/o".into()]), "a new mount is not");
        assert!(!covers(&approved, svc, ServerId::new(), std::slice::from_ref(&certs)), "another node is not");
        assert!(!covers(&approved, ServiceId::new(), node, std::slice::from_ref(&certs)), "another service is not");
        assert!(
            !covers(&job(svc, node, false, &[&certs]), svc, node, std::slice::from_ref(&certs)),
            "no MFA, no approval"
        );

        let mut restart = approved.clone();
        restart.payload["action"] = json!("restart");
        assert!(!covers(&restart, svc, node, std::slice::from_ref(&certs)), "only a deploy approves");

        for status in [JobStatus::Failed, JobStatus::Cancelled, JobStatus::Running] {
            let mut j = approved.clone();
            j.status = status;
            assert!(!covers(&j, svc, node, std::slice::from_ref(&certs)), "a {status:?} deploy approves nothing");
        }
    }

    #[test]
    fn an_approval_from_before_the_flag_counts_only_without_mfa() {
        let old = json!({
            "job": JobId::new(), "fingerprint": "f", "by": Principal::User(UserId::new()), "at": Timestamp(1),
        });
        let old: Record = serde_json::from_value(old).unwrap();
        assert!(old.counts(&rules(false, None)) && !old.counts(&rules(true, None)));
        assert!(Record { verified: true, ..old }.counts(&rules(true, None)));
    }

    fn rules(mfa_required: bool, days: Option<u64>) -> ApprovalRules {
        let day = Duration::from_secs(24 * 3600);
        ApprovalRules {
            mfa_required,
            max_age: days.map(|d| day * u32::try_from(d).unwrap()),
            now: Timestamp(0).plus(day * 30),
        }
    }

    #[test]
    fn an_approval_expires_only_where_a_limit_is_set() {
        let r = Record {
            job: JobId::new(),
            fingerprint: "f".into(),
            by: Principal::User(UserId::new()),
            at: Timestamp(0),
            verified: true,
            proof: Some(ApprovalProof::ElevatedToken),
        };
        assert!(r.counts(&rules(true, None)), "no limit");
        assert!(r.counts(&rules(true, Some(31))));
        assert!(!r.counts(&rules(true, Some(30))), "at the limit it is over");
        assert!(!r.counts(&rules(false, Some(1))), "also where MFA is not required");
        assert_eq!(serde_json::to_value(&r).unwrap()["proof"], "elevated_token");
    }

    #[test]
    fn the_fingerprint_ignores_only_the_image_tag() {
        let app = |image: &str, port: &str| Service {
            id: ServiceId::new(),
            workspace_id: forge_core::WorkspaceId::new(),
            environment_id: forge_core::EnvironmentId::new(),
            name: "api".into(),
            runtime: forge_core::model::Runtime::Container.into(),
            spec: json!({ "image": image, "ports": [port], "volumes": ["/home/app/data:/data"] }),
            env: vec![],
            created_by: Principal::User(UserId::new()),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
            version: 1,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        };
        let base = fingerprint(&app("ghcr.io/acme/api:v1", "8080:8080"));
        assert_eq!(base, fingerprint(&app("ghcr.io/acme/api:v2", "8080:8080")), "a new tag keeps it");
        assert_eq!(base, fingerprint(&app("ghcr.io/acme/api@sha256:abc", "8080:8080")));
        assert_ne!(base, fingerprint(&app("ghcr.io/evil/api:v1", "8080:8080")), "another repository voids it");
        assert_ne!(base, fingerprint(&app("ghcr.io/acme/api:v1", "9090:8080")), "any other change voids it");
        assert_eq!(repository("registry:5000/team/app:v1"), "registry:5000/team/app");
    }

    #[test]
    fn a_restart_does_not_approve() {
        let (svc, node) = (ServiceId::new(), ServerId::new());
        let certs = "/etc/letsencrypt:/certs:ro".to_owned();
        let approved = job(svc, node, true, &[&certs]);
        let mut restart = approved.clone();
        restart.payload["action"] = json!("restart");
        assert!(!covers(&restart, svc, node, &[certs]), "only a deploy approves");
    }
}
