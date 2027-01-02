//! Check periods, app descriptors and the files they are kept in.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use forge_catalog::apps::{AppSpec, Runtime};
use forge_catalog::health::{ApplySpec, HealthPolicy};
use serde::{Deserialize, Serialize};

use super::error::{HealthError, HealthResult};
use crate::error::AgentResult;

/// Time between checks of one app.
pub const PERIOD: Duration = Duration::from_secs(10);
/// Consecutive failures before a check turns failing.
pub const FAILURE_THRESHOLD: u32 = 3;
/// TCP connect timeout.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// Checks running at once on this node.
pub(crate) const MAX_CONCURRENT: usize = 8;
/// How long a reported value counts as current: three periods, but never
/// less than about three long-poll holds, so reports arriving with the next
/// heartbeat are still fresh.
pub const FRESH_FOR: Duration = Duration::from_secs(90);

pub(crate) static DIR: OnceLock<PathBuf> = OnceLock::new();
/// A descriptor was written: the loop reloads them at its next tick.
pub(crate) static CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the node needs to check one app: no environment, no secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Descriptor {
    pub environment: String,
    pub name: String,
    pub runtime: Runtime,
    pub listen_port: Option<u16>,
    pub default_checks: bool,
    /// Readiness checks are configured, so the default doesn't report readiness.
    pub has_readiness: bool,
    /// The configured checks (absent in descriptors of older agents).
    #[serde(default)]
    pub policy: HealthPolicy,
    /// The policy revision Forge sent with [`apply`]; 0 after a deploy.
    #[serde(default)]
    pub revision: i64,
    /// Addresses of the fleet's other nodes, as Forge sent them with the
    /// policy: never a probe target.
    #[serde(default)]
    pub fleet: Vec<std::net::IpAddr>,
    /// The copy checked (#73): `a`/`b`, or empty for the single instance.
    #[serde(default)]
    pub slot: String,
    /// An adopted systemd unit (D-186), checked instead of Forge's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub adopted_unit: String,
    /// Published ports `127.0.0.1` does not reach, with their address: where
    /// a probe without a host connects.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub published: BTreeMap<u16, IpAddr>,
}

impl Descriptor {
    #[must_use]
    pub fn from_spec(spec: &AppSpec) -> Self {
        let health = spec.health.clone().unwrap_or_default();
        Self {
            environment: spec.environment.clone(),
            name: spec.name.clone(),
            runtime: spec.runtime,
            listen_port: spec.listen_port,
            default_checks: health.default_checks,
            has_readiness: !health.readiness.is_empty(),
            policy: health,
            revision: 0,
            fleet: Vec::new(),
            slot: spec.slot.clone(),
            adopted_unit: spec.adopted_unit.clone(),
            published: forge_catalog::health::published_addresses(&spec.ports),
        }
    }

    pub(crate) fn from_apply(mut a: ApplySpec) -> Self {
        a.fleet.truncate(forge_catalog::health::MAX_FLEET_ADDRESSES);
        Self {
            environment: a.environment,
            name: a.name,
            runtime: a.runtime,
            listen_port: a.listen_port,
            default_checks: a.policy.default_checks,
            has_readiness: !a.policy.readiness.is_empty(),
            policy: a.policy,
            revision: a.revision,
            fleet: a.fleet,
            slot: a.slot,
            adopted_unit: a.unit,
            published: a.published,
        }
    }

    pub(crate) fn key(&self) -> String {
        format!("{}-{}", self.environment, self.name)
    }

    /// systemd unit or container name.
    pub(crate) fn unit(&self) -> String {
        if !self.adopted_unit.is_empty() {
            return self.adopted_unit.trim_end_matches(".service").to_owned();
        }

        if self.slot.is_empty() {
            format!("forge-app-{}", self.key())
        } else {
            format!("forge-app-{}--{}", self.key(), self.slot)
        }
    }
}

/// Sets the descriptor directory (`<state>/health`); called once at start.
pub fn init(state_dir: &Path) {
    let _ = DIR.set(state_dir.join("health"));
}

/// Where the descriptors are kept, once [`init`] ran. One per process: the
/// first agent started in it decides (integration tests run several).
#[must_use]
pub fn descriptor_dir() -> Option<&'static Path> {
    DIR.get().map(PathBuf::as_path)
}

pub(crate) fn file_of(dir: &Path, environment: &str, name: &str) -> PathBuf {
    // Slugs are `[a-z0-9-]`, so `--` can't occur inside either part.
    dir.join(format!("{environment}--{name}.json"))
}

/// Records the app after a successful deploy (best effort: health checking
/// must never fail a deploy).
pub fn on_deployed(spec: &AppSpec) {
    let Some(dir) = DIR.get() else { return };
    let mut d = Descriptor::from_spec(spec);

    // A deploy carries no fleet list: keep the one Forge sent last, until
    // the policy arrives again.
    if let Some(before) = load_one(dir, &d.environment, &d.name) {
        d.fleet = before.fleet;
    }

    if let Err(e) = save(dir, &d) {
        tracing::warn!(app = %d.key(), error = %e, "could not save the health descriptor");
    }
}

pub(crate) fn save(dir: &Path, d: &Descriptor) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.tmp", d.key()));
    std::fs::write(&tmp, serde_json::to_vec(d).unwrap_or_default())?;
    std::fs::rename(tmp, file_of(dir, &d.environment, &d.name))?;
    CHANGED.store(true, std::sync::atomic::Ordering::SeqCst);

    Ok(())
}

/// The signed app command `health`: replaces the health policy of an app
/// that is deployed on this node, without a redeploy. `spec_json` is a
/// [`ApplySpec`]; the policy is validated again here. An adopted systemd
/// unit (D-186) is never deployed: its first policy creates the descriptor.
pub fn apply(spec_json: &str) -> AgentResult<serde_json::Value> {
    let dir = DIR.get().ok_or(HealthError::NotSetUp)?;

    Ok(apply_in(dir, spec_json)?)
}

pub(crate) fn apply_in(dir: &Path, spec_json: &str) -> HealthResult<serde_json::Value> {
    let a: ApplySpec = serde_json::from_str(spec_json).map_err(HealthError::BadSpec)?;

    if !forge_catalog::apps::valid_slug(&a.environment, 40) || !forge_catalog::apps::valid_slug(&a.name, 40) {
        return Err(HealthError::BadAppName);
    }

    if let Some(e) = a.policy.validate().first() {
        return Err(HealthError::BadPolicy { field: e.field.clone(), message: e.message.clone() });
    }

    if !valid_adopted_unit(a.runtime, &a.unit) {
        return Err(HealthError::BadUnit);
    }

    if a.unit.is_empty() && !file_of(dir, &a.environment, &a.name).exists() {
        return Err(HealthError::NotDeployed { environment: a.environment, name: a.name });
    }

    let d = Descriptor::from_apply(a);
    save(dir, &d).map_err(HealthError::Save)?;

    Ok(serde_json::json!({ "applied": true, "revision": d.revision }))
}

/// Whether the policy in `spec_json` has exec or shell checks: the node's
/// helper must hold it before the agent runs it (D-111). `false` for a
/// spec that doesn't parse; [`apply`] reports that.
#[must_use]
pub fn runs_code(spec_json: &str) -> bool {
    serde_json::from_str::<ApplySpec>(spec_json).is_ok_and(|a| a.policy.runs_code())
}

/// Whether the policy in `spec_json` may be applied only if the node's
/// helper took it too: it has exec or shell checks, or the policy it
/// replaces had some. In the second case the helper still holds command
/// checks that the new policy removes; applying it here alone would leave
/// them runnable there.
#[must_use]
pub fn helper_must_take(spec_json: &str) -> bool {
    let Some(dir) = DIR.get() else { return runs_code(spec_json) };
    helper_must_take_in(dir, spec_json)
}

pub(crate) fn helper_must_take_in(dir: &Path, spec_json: &str) -> bool {
    let Ok(new) = serde_json::from_str::<ApplySpec>(spec_json) else { return false };
    new.policy.runs_code() || load_one(dir, &new.environment, &new.name).is_some_and(|held| held.policy.runs_code())
}

/// The saved descriptor of one app, if there is a readable one.
pub(crate) fn load_one(dir: &Path, environment: &str, name: &str) -> Option<Descriptor> {
    serde_json::from_slice(&std::fs::read(file_of(dir, environment, name)).ok()?).ok()
}

/// Forgets the app after it was removed.
pub fn on_removed(spec: &AppSpec) {
    if let Some(dir) = DIR.get() {
        let _ = std::fs::remove_file(file_of(dir, &spec.environment, &spec.name));
    }
}

/// No adopted unit, or one Forge may adopt, of a native service.
fn valid_adopted_unit(runtime: Runtime, unit: &str) -> bool {
    unit.is_empty() || (runtime == Runtime::Systemd && forge_catalog::apps::valid_adoptable_unit(unit))
}

pub(crate) fn load_all(dir: &Path) -> Vec<Descriptor> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<Descriptor>(&std::fs::read(e.path()).ok()?).ok())
        // The agent wrote these itself, but a damaged or planted file must not
        // name a unit or container outside the app's own (forge-app-<ns>-<app>)
        // or an adoptable unit.
        .filter(|d| forge_catalog::apps::valid_slug(&d.environment, 40) && forge_catalog::apps::valid_slug(&d.name, 40))
        .filter(|d| valid_adopted_unit(d.runtime, &d.adopted_unit))
        .collect()
}

/// Ports declared by more than one app on this node.
#[must_use]
pub fn ambiguous_ports(apps: &[Descriptor]) -> Vec<u16> {
    let mut count: HashMap<u16, usize> = HashMap::new();

    for p in apps.iter().filter(|a| a.runtime == Runtime::Systemd).filter_map(|a| a.listen_port) {
        *count.entry(p).or_default() += 1;
    }

    let mut out: Vec<u16> = count.into_iter().filter(|(_, n)| *n > 1).map(|(p, _)| p).collect();
    out.sort_unstable();

    out
}
