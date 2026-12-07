//! Watched image tags for compose stacks (D-201, after D-195 and D-199).
//!
//! A stack can follow the tags its images name. The images are read from
//! the stack's latest revision with its `.env` applied, so an image written
//! `app:${FORGE_TAG}` follows the tag `FORGE_TAG` holds now (a webhook sets
//! it, D-197). On each due check the server asks every image's registry for
//! the digest of its tag and combines them into one fingerprint. When the
//! fingerprint changes, the stack is deployed again with `pull` on every
//! node of its plan, as the person who turned the watch on.
//!
//! Everything else is the service watch's ([`crate::tag_watch`]): the
//! registry allowlist is checked on every pass, the stored credential goes
//! only to a trusted token realm, the watch follows its deploy jobs (up to
//! [`crate::tag_watch::MAX_DEPLOY_ATTEMPTS`] tries per fingerprint), jobs
//! carry an idempotency key, and a check merges only its own fields over
//! the stored watch.
//!
//! Stacks have no stored privileged approval: a stack whose plan needs
//! privileged settings is held (audited), like a webhook delivery, until an
//! administrator deploys it by hand. A stack in a Swarm cluster is not
//! watched.
//!
//! The deploy pins every image to the digest the check read (D-204), so a
//! tag that moves again before the pull changes nothing and all nodes run
//! the same images. Jobs are submitted node by node; one that fails to
//! submit holds the watch, and the idempotency key makes the next pass
//! submit only the missing ones.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::model::{AuditEvent, AuditOutcome, NewJob};
use forge_core::ports::{AuditRecorder, ServerRepository, SettingsRepository, TenancyRepository};
use forge_core::stacks::{Stack, StackRepository};
use forge_core::{AuthzContext, DomainError, DomainResult, EntityKind, EntityRef, JobId, StackId, Timestamp};
use futures::{FutureExt, StreamExt};
use serde_json::{Value, json};

use crate::stacks::{Deps, ns_slug, open_env, parse_compose, plan};
use crate::state::AppState;
use crate::tag_watch::{
    ImageRef, MAX_DEPLOY_ATTEMPTS, MAX_INTERVAL, MIN_INTERVAL, Registry, Step, Watch, decide, due, follow_deploy,
    registry_allowed, save_at, still_set,
};

/// Settings key prefix: `stack.tag_watch.<stack>` holds a [`Watch`].
const KEY_PREFIX: &str = "stack.tag_watch.";
/// Audit actions.
pub const AUDIT_SET: &str = "stack.tag_watch.set";
pub const AUDIT_OFF: &str = "stack.tag_watch.off";
pub const AUDIT_REDEPLOY: &str = "stack.tag_watch.redeploy";
pub const AUDIT_HELD: &str = "stack.tag_watch.held";
pub const AUDIT_FAILING: &str = "stack.tag_watch.failing";
/// Failed checks in a row that are audited once.
const FAILURES_REPORTED: u32 = 3;
/// The actor of the loop's own audit records.
const ACTOR: &str = "system:tag-watch";
/// Stacks checked at the same time in one pass.
const CONCURRENCY: usize = 4;
/// Most images one stack watch asks for.
pub const MAX_IMAGES: usize = 50;
/// Registry lookups of one stack running at the same time.
const IMAGE_CONCURRENCY: usize = 4;
/// Longest one stack's registry lookups may take in a pass.
const STACK_DEADLINE: std::time::Duration = std::time::Duration::from_secs(120);

fn key(id: StackId) -> String {
    format!("{KEY_PREFIX}{id}")
}

/// The watch of stack `id`, if any.
pub async fn get(settings: &dyn SettingsRepository, id: StackId) -> DomainResult<Option<Watch>> {
    crate::tag_watch::get_at(settings, &key(id)).await
}

pub async fn put(settings: &dyn SettingsRepository, id: StackId, w: &Watch, now: Timestamp) -> DomainResult<()> {
    crate::tag_watch::put_at(settings, &key(id), w, now).await
}

pub async fn remove(settings: &dyn SettingsRepository, id: StackId) -> DomainResult<()> {
    settings.delete_setting(&key(id)).await
}

/// The images of the stack's latest revision with its `.env` applied, one
/// each, sorted.
/// `envelope` opens the stack's sealed environment.
pub async fn images(
    state: &crate::platform::Platform,
    envelope: &forge_secrets::Envelope,
    stack: &Stack,
) -> DomainResult<Vec<String>> {
    let rev = state
        .store
        .get_revision(stack.id, stack.revision)
        .await?
        .ok_or_else(|| DomainError::NotFound("revision missing".into()))?;
    let env = open_env(envelope, stack.id, stack.env_sealed.as_deref()).map_err(DomainError::internal)?;
    let tree = parse_compose(&rev.content).map_err(DomainError::Invalid)?;
    let tree = forge_catalog::stacks::interpolate(&tree, &env).map_err(DomainError::Invalid)?;

    Ok(images_of(&tree))
}

/// `images` when there are at most [`MAX_IMAGES`]: a revision uploaded after
/// the watch was set may name more, and the watch then holds.
fn within_limit(images: Vec<String>) -> DomainResult<Vec<String>> {
    if images.len() > MAX_IMAGES {
        return Err(DomainError::Invalid(format!(
            "the stack names {} images; a watched stack has at most {MAX_IMAGES}",
            images.len()
        )));
    }

    Ok(images)
}

/// Every service's `image` in `tree`, one each, sorted.
#[must_use]
pub fn images_of(tree: &Value) -> Vec<String> {
    let set: BTreeSet<String> = tree
        .get("services")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|s| s.get("image").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();

    set.into_iter().collect()
}

/// Checks a new watch: an interval in range, at least one image, each with
/// a tag on a registry the server may ask (`known`: stored in Forge).
pub fn check(images: &[String], interval: u32, known: &dyn Fn(&str) -> bool) -> Result<(), String> {
    if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&interval) {
        return Err(format!("the interval is {MIN_INTERVAL} to {MAX_INTERVAL} minutes"));
    }

    if images.is_empty() {
        return Err("the stack names no images".into());
    }

    if images.len() > MAX_IMAGES {
        return Err(format!("a watched stack has at most {MAX_IMAGES} images"));
    }

    for image in images {
        registry_allowed(&ImageRef::parse(image)?, known(image))?;
    }

    Ok(())
}

/// One digest for the whole stack: `sha256:` of the sorted
/// `image digest` lines, so any image moving changes it.
#[must_use]
pub fn fingerprint(digests: &BTreeMap<String, String>) -> String {
    let lines: String = digests.iter().map(|(i, d)| format!("{i} {d}\n")).collect();

    format!("sha256:{}", forge_secrets::crypto::sha256_hex(lines.as_bytes()))
}

/// One pass over the due stack watches.
pub async fn pass(state: &AppState, http: &Registry) -> DomainResult<()> {
    let now = state.clock.now();
    let watches: Vec<(StackId, Watch)> = state
        .store
        .all_settings()
        .await?
        .into_iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix(KEY_PREFIX)?.parse().ok()?;
            serde_json::from_str(&v).ok().map(|w| (id, w))
        })
        .filter(|(_, w)| due(w, now))
        .collect();

    // One failing stack never stops the others.
    futures::stream::iter(watches)
        .for_each_concurrent(CONCURRENCY, |(id, w)| async move {
            if let Err(e) = check_one(state, http, id, w, now).await {
                tracing::warn!(stack = %id, error = %e, "stack tag watch check failed");
            }
        })
        .await;

    Ok(())
}

/// The digest of each image's tag, or why one could not be read. A few
/// registries are asked at once, and the whole stack has
/// [`STACK_DEADLINE`], so one slow stack cannot hold up a pass.
async fn read_digests(
    state: &AppState,
    http: &Registry,
    stack: &Stack,
    images: &[String],
) -> DomainResult<Result<BTreeMap<String, String>, String>> {
    let lookups = futures::stream::iter(images.to_vec())
        .map(|image| async move { read_digest(state, http, stack, &image).await }.boxed())
        .buffered(IMAGE_CONCURRENCY)
        .collect::<Vec<_>>();

    let Ok(results) = tokio::time::timeout(STACK_DEADLINE, lookups).await else {
        return Ok(Err(format!("the registries did not answer within {} s", STACK_DEADLINE.as_secs())));
    };

    let mut digests = BTreeMap::new();

    for (image, result) in images.iter().zip(results) {
        match result? {
            Ok(d) => digests.insert(image.clone(), d),
            Err(e) => return Ok(Err(e)),
        };
    }

    Ok(Ok(digests))
}

/// The digest of one image's tag, or why it could not be read.
async fn read_digest(
    state: &AppState,
    http: &Registry,
    stack: &Stack,
    image: &str,
) -> DomainResult<Result<String, String>> {
    let known = state.registries.for_image(stack.workspace_id, image).await?.is_some();

    // The images may have changed since the watch was set.
    let r = match ImageRef::parse(image).and_then(|r| registry_allowed(&r, known).map(|()| r)) {
        Ok(r) => r,
        Err(e) => return Ok(Err(e)),
    };

    let creds = state.registries.basic_for(stack.workspace_id, image).await?;

    Ok(http.digest(&r, creds.as_ref()).await)
}

async fn check_one(state: &AppState, http: &Registry, id: StackId, mut w: Watch, now: Timestamp) -> DomainResult<()> {
    // A deleted stack takes its watch with it.
    let Some(stack) = state.store.get_stack(id).await? else { return remove(&state.store, id).await };
    let k = key(id);
    let started_from = w.clone();
    w.checked_at = Some(now);

    let images = match images(state, &state.envelope, &stack).await.and_then(within_limit) {
        Ok(i) => i,
        Err(DomainError::Invalid(e) | DomainError::NotFound(e)) => {
            w.last_error = Some(e);
            w.result = Some("held".into());

            return save_at(&state.store, &k, &w, now).await;
        }
        Err(e) => return Err(e),
    };

    let in_flight = follow_deploy(state, &mut w).await?;

    let pins = match read_digests(state, http, &stack, &images).await? {
        Ok(d) => d,
        Err(e) => {
            w.failures = w.failures.saturating_add(1);
            w.result = Some("registry error".into());

            if w.failures == FAILURES_REPORTED {
                let details = json!({ "stack": stack.name, "failures": w.failures, "error": e });
                record(state, &stack, AUDIT_FAILING, AuditOutcome::Failure, details).await;
            }

            w.last_error = Some(e);

            return save_at(&state.store, &k, &w, now).await;
        }
    };

    let digest = fingerprint(&pins);

    // A new fingerprint starts with a clean count of failed deploys.
    if w.digest.as_deref() != Some(digest.as_str()) {
        w.deploy_failures = 0;
    }

    let mut step = decide(&w, &digest, now);
    w.digest = Some(digest.clone());
    w.last_error = None;
    w.failures = 0;

    if step == Step::Deploy && in_flight {
        step = Step::Hold;
        w.last_error = Some("the previous deploy is still running".into());
    } else if step == Step::Deploy && w.deploy_failures >= MAX_DEPLOY_ATTEMPTS {
        step = Step::Hold;
        w.last_error =
            Some(format!("{MAX_DEPLOY_ATTEMPTS} deploys failed; deploy the stack by hand or set the watch again"));
    }

    w.pending = step == Step::Hold;
    w.result = Some(
        match step {
            Step::Same => "unchanged",
            Step::Hold => "held",
            Step::Deploy => "redeployed",
        }
        .into(),
    );

    // Turned off or set again while the registries were asked: deploy nothing.
    if step == Step::Deploy && !still_set(&state.store, &k, &started_from).await? {
        return Ok(());
    }

    if step == Step::Deploy {
        match redeploy(state, &stack, &w, &digest, &pins).await {
            Ok(jobs) => {
                w.triggered = Some(digest.clone());
                w.triggered_jobs.clone_from(&jobs);
                let details = json!({ "stack": stack.name, "images": images, "digest": digest, "jobs": jobs });
                record(state, &stack, AUDIT_REDEPLOY, AuditOutcome::Success, details).await;
            }
            Err(why) => {
                w.last_error = Some(why.clone());
                w.pending = true;
                w.result = Some("held".into());
                let details = json!({ "stack": stack.name, "digest": digest, "reason": why });
                record(state, &stack, AUDIT_HELD, AuditOutcome::Denied, details).await;
            }
        }
    }

    save_at(&state.store, &k, &w, now).await
}

/// Submits a pulling deploy of the stack's latest revision on every node
/// of its plan, as the watch's owner, with every image pinned to the
/// digest the check read (`pins`), so all nodes run the same images. Each job has the key
/// `stack-tag-watch:<stack>:<node>:<digest>:<attempt>`, so submitting again
/// after a partial failure does not deploy twice. Everything is checked
/// before anything starts.
async fn redeploy(
    state: &AppState,
    stack: &Stack,
    w: &Watch,
    digest: &str,
    pins: &BTreeMap<String, String>,
) -> Result<Vec<JobId>, String> {
    if state.swarm.swarm_of_environment(stack.environment_id).await.map_err(|e| e.to_string())?.is_some() {
        return Err("a stack in a Swarm cluster is not watched".into());
    }

    let rev = state
        .store
        .get_revision(stack.id, stack.revision)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("revision missing")?;
    let env = open_env(&state.envelope, stack.id, stack.env_sealed.as_deref()).map_err(|e| e.to_string())?;
    let ns = ns_slug(&state.store.get_environment(stack.environment_id).await.map_err(|e| e.to_string())?.name);
    let deps = Deps {
        servers: &state.store,
        clusters: &state.store,
        fabrics: &state.store,
        files: &state.store,
        facts: &state.store,
        forge_dns: state.config.dns.second_tier(),
    };
    let p = plan(
        &deps,
        stack.workspace_id,
        stack.default_server,
        &ns,
        &stack.name,
        stack.dir.as_deref(),
        &rev.content,
        &env,
        true,
    )
    .await?;
    p.report.ensure(true)?;

    // No stored approval exists for stacks: privileged settings wait for
    // an administrator with MFA.
    if p.report.privileged {
        return Err("the stack has privileged settings; an administrator with MFA must deploy it".into());
    }

    let mut jobs = Vec::new();

    for n in &p.nodes {
        // The node must still exist; the job checks the rest at every step.
        state.store.get_server(n.server_id).await.map_err(|e| e.to_string())?;
        let job = state
            .jobs
            .submit(NewJob {
                kind: crate::jobs::stack::KIND.into(),
                workspace_id: Some(stack.workspace_id),
                resource: EntityRef::new(EntityKind::Environment, stack.environment_id),
                principal: w.by.clone(),
                context: AuthzContext::default(),
                idempotency_key: Some(format!(
                    "stack-tag-watch:{}:{}:{digest}:{}",
                    stack.id, n.server_id, w.deploy_failures
                )),
                payload: json!({
                    "stack_id": stack.id, "server_id": n.server_id, "op": "deploy", "revision": stack.revision,
                    "services": [], "pull": true, "privileged": false, "pins": pins,
                }),
                max_attempts: 2,
            })
            .await
            .map_err(|e| e.to_string())?;
        jobs.push(job.id);
    }

    if jobs.is_empty() {
        return Err("the stack has no node to deploy on".into());
    }

    Ok(jobs)
}

async fn record(state: &AppState, stack: &Stack, action: &str, outcome: AuditOutcome, details: Value) {
    let ev = AuditEvent::new(ACTOR, action, EntityRef::new(EntityKind::Environment, stack.environment_id), outcome)
        .in_org(Some(stack.workspace_id))
        .with_details(details);

    if let Err(e) = state.audit.record(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_read_once_each() {
        let tree = json!({ "services": {
            "web": { "image": "ghcr.io/acme/web:1.2" },
            "worker": { "image": "ghcr.io/acme/web:1.2" },
            "db": { "image": "postgres:16" },
            "built": { "command": "x" },
        }});
        assert_eq!(images_of(&tree), vec!["ghcr.io/acme/web:1.2".to_owned(), "postgres:16".to_owned()]);
    }

    #[test]
    fn any_image_moving_changes_the_fingerprint() {
        let a = BTreeMap::from([("a:1".to_owned(), "sha256:1".to_owned()), ("b:1".to_owned(), "sha256:2".to_owned())]);
        let mut b = a.clone();
        b.insert("b:1".into(), "sha256:3".into());
        assert_ne!(fingerprint(&a), fingerprint(&b));
        assert_eq!(fingerprint(&a), fingerprint(&a.clone()));
        assert!(fingerprint(&a).starts_with("sha256:"));
    }

    #[test]
    fn a_watch_needs_tagged_images_on_allowed_registries() {
        let none = |_: &str| false;
        assert!(check(&["nginx:1.27".into()], 15, &none).is_ok());
        assert!(check(&["nginx:1.27".into()], 1, &none).is_err(), "interval");
        assert!(check(&[], 15, &none).is_err(), "no images");
        assert!(check(&["registry.example.test/team/app".into()], 15, &none).is_err(), "unknown registry");
        assert!(check(&["registry.example.test/team/app".into()], 15, &|_| true).is_ok());
        assert!(check(&["app@sha256:abc".into()], 15, &none).is_err(), "pinned digest");
    }

    #[test]
    fn too_many_images_hold_the_watch() {
        let many: Vec<String> = (0..=MAX_IMAGES).map(|i| format!("app{i}:1")).collect();
        assert!(matches!(within_limit(many), Err(DomainError::Invalid(_))));
        assert_eq!(within_limit(vec!["a:1".into()]).unwrap(), vec!["a:1".to_owned()]);
    }
}
