//! Swarm settings of a service: mode, replicas, placement, restart and update
//! policies, published ports, and the secrets and configs it mounts.

use serde::{Deserialize, Serialize};

use super::*;

/// Swarm-managed label marking services Forge owns.
pub const MANAGED_LABEL: &str = "forge.managed";
const MAX_REPLICAS: u32 = 1000;
const MAX_CONSTRAINTS: usize = 32;
pub(super) const NANOS: u64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceMode {
    /// `replicas` tasks, placed by the scheduler.
    #[default]
    Replicated,
    /// One task on every node that matches the constraints.
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestartCondition {
    #[default]
    Any,
    OnFailure,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateOrder {
    /// New task first, then the old one stops (no gap; needs room).
    #[default]
    StartFirst,
    /// Old task stops first (a short gap per task).
    StopFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureAction {
    /// Roll back to the previous spec (Forge's default).
    #[default]
    Rollback,
    Pause,
    Continue,
}

impl FailureAction {
    pub(super) const fn as_docker(self) -> &'static str {
        match self {
            Self::Rollback => "rollback",
            Self::Pause => "pause",
            Self::Continue => "continue",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishMode {
    /// The routing mesh: every node answers on the port.
    #[default]
    Ingress,
    /// Only nodes running a task answer (one task per node per port).
    Host,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestartPolicy {
    #[serde(default)]
    pub condition: RestartCondition,
    /// `0` = unlimited.
    #[serde(default)]
    pub max_attempts: u32,
    #[serde(default = "five")]
    pub delay_secs: u32,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self { condition: RestartCondition::Any, max_attempts: 0, delay_secs: 5 }
    }
}

/// How Swarm rolls out a new spec (also used, reversed, for rollbacks).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePolicy {
    /// Tasks updated at once (`0` = all).
    #[serde(default = "one")]
    pub parallelism: u32,
    #[serde(default)]
    pub delay_secs: u32,
    #[serde(default)]
    pub order: UpdateOrder,
    #[serde(default)]
    pub failure_action: FailureAction,
    /// How long each task is watched for failure after it starts.
    #[serde(default = "ten")]
    pub monitor_secs: u32,
    /// Share of failed tasks tolerated (0.0–1.0).
    #[serde(default)]
    pub max_failure_ratio: f32,
}

impl Eq for UpdatePolicy {}

impl Default for UpdatePolicy {
    fn default() -> Self {
        Self {
            parallelism: 1,
            delay_secs: 0,
            order: UpdateOrder::StartFirst,
            failure_action: FailureAction::Rollback,
            monitor_secs: 10,
            max_failure_ratio: 0.0,
        }
    }
}

/// What Swarm needs beyond the container itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwarmSettings {
    /// Docker service name; empty: `<environment>-<service>`. Docker cannot
    /// rename a service, so it applies when the service is first created.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub mode: ServiceMode,
    /// Tasks in replicated mode.
    #[serde(default = "one")]
    pub replicas: u32,
    /// Placement constraints, e.g. `node.role==worker`, `node.labels.zone==a`.
    #[serde(default)]
    pub constraints: Vec<String>,
    /// Spread tasks evenly over the values of these node labels, e.g.
    /// `node.labels.zone`.
    #[serde(default)]
    pub spread: Vec<String>,
    /// Tasks per node at most (`0` = no limit).
    #[serde(default)]
    pub max_per_node: u32,
    #[serde(default)]
    pub restart: RestartPolicy,
    #[serde(default)]
    pub update: UpdatePolicy,
    #[serde(default)]
    pub publish: PublishMode,
    /// Forge Swarm secrets mounted as files (D-171).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<FileRef>,
    /// Forge Swarm configs mounted as files (D-171).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub configs: Vec<FileRef>,
    /// How environment variables marked secret reach the tasks.
    #[serde(default, skip_serializing_if = "SecretEnv::is_env")]
    pub secret_env: SecretEnv,
}

/// How secret environment variables reach a Swarm service's tasks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretEnv {
    /// As plain variables: visible in `docker service inspect` on managers.
    #[default]
    Env,
    /// As Swarm secrets: the file `/run/secrets/<KEY>` and the variable
    /// `<KEY>_FILE` naming it; the value is not in the service spec.
    Files,
}

impl SecretEnv {
    #[must_use]
    pub fn is_env(&self) -> bool {
        *self == Self::Env
    }
}

/// A Forge secret or config mounted into the tasks as a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRef {
    /// The Forge name (`db_password`); the newest version is mounted.
    pub name: String,
    /// Secrets: a file name under `/run/secrets/` (default: the name).
    /// Configs: an absolute path (default `/<name>`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
    #[serde(default = "zero_id")]
    pub uid: String,
    #[serde(default = "zero_id")]
    pub gid: String,
    /// File mode, e.g. `0o440` = 288.
    #[serde(default = "read_mode")]
    pub mode: u32,
}

fn zero_id() -> String {
    "0".to_owned()
}

const fn read_mode() -> u32 {
    0o444
}

impl FileRef {
    pub fn validate(&self, kind: crate::swarm_stack::ObjectKind) -> Result<(), String> {
        if !crate::swarm_stack::object_name_ok(&self.name) {
            return Err(format!("`{}`: names use a-z, 0-9, `_` and `-`", self.name));
        }

        let target_ok = match kind {
            crate::swarm_stack::ObjectKind::Secret => {
                self.target.is_empty()
                    || (self.target.len() <= 255
                        && self.target.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')))
                    || container_path_ok(&self.target)
            }
            crate::swarm_stack::ObjectKind::Config => self.target.is_empty() || container_path_ok(&self.target),
        };

        if !target_ok {
            return Err(format!("`{}`: invalid file target `{}`", self.name, self.target));
        }

        let id_ok = |v: &str| (1..=10).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit());
        if !id_ok(&self.uid) || !id_ok(&self.gid) || self.mode > 0o777 {
            return Err(format!("`{}`: uid and gid are numbers, mode at most 0777", self.name));
        }

        Ok(())
    }

    /// The file target in the container.
    #[must_use]
    pub fn file(&self, kind: crate::swarm_stack::ObjectKind) -> String {
        match (kind, self.target.is_empty()) {
            (crate::swarm_stack::ObjectKind::Secret, true) => self.name.clone(),
            (crate::swarm_stack::ObjectKind::Config, true) => format!("/{}", self.name),
            _ => self.target.clone(),
        }
    }
}

/// A resolved secret or config of a [`ServiceDef`]: the exact Docker
/// object (version) and its file. The node looks the object id up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectMount {
    pub kind: crate::swarm_stack::ObjectKind,
    /// `<name>.v<N>`.
    pub docker_name: String,
    pub file: String,
    pub uid: String,
    pub gid: String,
    pub mode: u32,
}

impl Default for SwarmSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: ServiceMode::Replicated,
            replicas: 1,
            constraints: Vec::new(),
            spread: Vec::new(),
            max_per_node: 0,
            restart: RestartPolicy::default(),
            update: UpdatePolicy::default(),
            publish: PublishMode::Ingress,
            secrets: Vec::new(),
            configs: Vec::new(),
            secret_env: SecretEnv::Env,
        }
    }
}

const fn one() -> u32 {
    1
}
const fn five() -> u32 {
    5
}
const fn ten() -> u32 {
    10
}

/// `node.<field>`, `engine.labels.<x>` or `node.labels.<x>`, `==` or `!=`, a value.
fn constraint_ok(c: &str) -> bool {
    let Some((key, value)) = c.split_once("==").or_else(|| c.split_once("!=")) else { return false };
    let key = key.trim();
    let value = value.trim();
    let key_ok = ["node.id", "node.hostname", "node.role", "node.platform.os", "node.platform.arch"].contains(&key)
        || ["node.labels.", "engine.labels."].iter().any(|p| key.strip_prefix(p).is_some_and(label_name_ok));

    key_ok && !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

pub(super) fn label_name_ok(k: &str) -> bool {
    (1..=128).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

impl SwarmSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.secrets.len() + self.configs.len() > 64 {
            return Err("at most 64 secrets and configs".into());
        }

        for f in &self.secrets {
            f.validate(crate::swarm_stack::ObjectKind::Secret)?;
        }

        for f in &self.configs {
            f.validate(crate::swarm_stack::ObjectKind::Config)?;
        }

        if !self.name.is_empty() && !docker_name_ok(&self.name) {
            return Err(format!(
                "service name: lowercase letters, digits and `-`, starting with a letter or digit, up to {MAX_NAME} characters"
            ));
        }

        if self.mode == ServiceMode::Replicated && self.replicas > MAX_REPLICAS {
            return Err(format!("replicas: at most {MAX_REPLICAS}"));
        }

        if self.constraints.len() > MAX_CONSTRAINTS || !self.constraints.iter().all(|c| constraint_ok(c)) {
            return Err("constraints look like `node.role==worker` or `node.labels.zone==a`".into());
        }

        if self.spread.len() > 4
            || !self.spread.iter().all(|s| s.strip_prefix("node.labels.").is_some_and(label_name_ok))
        {
            return Err("spread uses node labels, e.g. `node.labels.zone` (at most 4)".into());
        }

        if !(0.0..=1.0).contains(&self.update.max_failure_ratio) {
            return Err("max failure ratio is between 0 and 1".into());
        }

        Ok(())
    }
}
