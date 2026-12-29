//! Parsing a deployment document: key normalisation, environment overlays and checks.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{API_VERSION, DeploymentDoc, KIND, MAX_NODES, MAX_STEPS, Replacement, RolloutPolicy, Strategy};

/// A problem with the document, at a dotted path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocError {
    pub path: String,
    pub message: String,
}

impl DocError {
    /// A problem at a dotted `path` (empty for the whole document).
    pub fn new(path: &str, message: impl Into<String>) -> Self {
        Self { path: path.to_owned(), message: message.into() }
    }
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() { f.write_str(&self.message) } else { write!(f, "{}: {}", self.path, self.message) }
    }
}

/// `camelCase` → `snake_case` (template and health keys follow the YAML's
/// style; the service's own fields are snake_case).
#[must_use]
pub fn snake(k: &str) -> String {
    let mut out = String::with_capacity(k.len() + 4);

    for c in k.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }

    out
}

/// Converts every key in `v` to snake_case, recursively.
#[must_use]
pub fn snake_keys(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (snake(&k), snake_keys(v))).collect()),
        Value::Array(a) => Value::Array(a.into_iter().map(snake_keys).collect()),
        other => other,
    }
}

/// RFC 7396 JSON merge patch.
pub fn merge_patch(target: &mut Value, patch: &Value) {
    let Value::Object(p) = patch else {
        *target = patch.clone();
        return;
    };

    if !target.is_object() {
        *target = Value::Object(serde_json::Map::new());
    }

    if let Value::Object(t) = target {
        for (k, v) in p {
            if v.is_null() {
                t.remove(k);
            } else {
                merge_patch(t.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
    }
}

/// Parses a document from its JSON form (the server reads the YAML), with
/// `overrides.<environment>` merged in. `environment` replaces
/// `metadata.environment` when given (`forge deploy apply --environment`).
pub fn parse(mut doc: Value, environment: Option<&str>) -> Result<DeploymentDoc, DocError> {
    if let Some(env) = environment {
        doc["metadata"]["environment"] = Value::String(env.to_owned());
    }

    let env = doc.pointer("/metadata/environment").and_then(Value::as_str).unwrap_or_default().to_owned();
    if let Some(patch) = doc.pointer(&format!("/spec/overrides/{env}")).cloned()
        && let Some(spec) = doc.get_mut("spec")
    {
        merge_patch(spec, &patch);
    }

    let d: DeploymentDoc = serde_json::from_value(doc).map_err(|e| DocError::new("", e.to_string()))?;
    d.check()?;

    Ok(d)
}

impl DeploymentDoc {
    fn check(&self) -> Result<(), DocError> {
        if self.api_version != API_VERSION {
            return Err(DocError::new("apiVersion", format!("must be {API_VERSION}")));
        }

        if self.kind != KIND {
            return Err(DocError::new("kind", format!("must be {KIND}")));
        }

        if !crate::apps::valid_slug(&self.metadata.name, 40) {
            return Err(DocError::new("metadata.name", "lowercase letters, digits and dashes, at most 40"));
        }

        if !crate::apps::valid_slug(&self.metadata.environment, 40) {
            return Err(DocError::new("metadata.environment", "the environment's slug, e.g. prod"));
        }

        if self.metadata.description.len() > 500 || self.metadata.description.contains(['\0', '\r']) {
            return Err(DocError::new("metadata.description", "at most 500 characters"));
        }

        self.spec.artifact.resolve(self.spec.runtime)?;

        for k in self.spec.env.keys() {
            if !crate::apps::valid_env_key(k) {
                return Err(DocError::new(&format!("spec.env.{k}"), "invalid variable name"));
            }
        }

        for k in &self.spec.secrets {
            if !crate::apps::valid_env_key(k) {
                return Err(DocError::new("spec.secrets", format!("invalid variable name `{k}`")));
            }

            if self.spec.env.contains_key(k) {
                return Err(DocError::new("spec.secrets", format!("`{k}` is also a plain variable")));
            }
        }

        for k in self.spec.template.keys() {
            if matches!(snake(k).as_str(), "env" | "environment" | "name" | "runtime" | "image" | "slot" | "health") {
                return Err(DocError::new(
                    &format!("spec.template.{k}"),
                    "set this with spec.env, metadata, spec.runtime, spec.artifact or spec.health",
                ));
            }
        }

        if let Some(p) = &self.spec.placement {
            if p.nodes.len() > MAX_NODES || p.replicas.is_some_and(|r| r == 0 || r as usize > MAX_NODES) {
                return Err(DocError::new("spec.placement", format!("between 1 and {MAX_NODES} nodes")));
            }

            if p.nodes.is_empty() && p.node_selector.is_empty() {
                return Err(DocError::new("spec.placement", "list nodes or a nodeSelector"));
            }
        }

        self.policy()?;

        Ok(())
    }

    /// The rollout policy the release carries.
    pub fn policy(&self) -> Result<RolloutPolicy, DocError> {
        let s = &self.spec.strategy;
        if s.kind == Strategy::Canary {
            if s.steps.is_empty() || s.steps.len() > MAX_STEPS {
                return Err(DocError::new("spec.strategy.steps", format!("a canary needs 1 to {MAX_STEPS} steps")));
            }

            let mut last = 0;

            for (i, st) in s.steps.iter().enumerate() {
                if st.weight == 0 || st.weight > 100 || st.weight <= last {
                    return Err(DocError::new(
                        &format!("spec.strategy.steps[{i}].weight"),
                        "weights rise from 1 to 100",
                    ));
                }

                last = st.weight;
            }
        } else if !s.steps.is_empty() {
            return Err(DocError::new("spec.strategy.steps", "only a canary has steps"));
        }

        if s.batch_size == Some(0) {
            return Err(DocError::new("spec.strategy.batchSize", "at least 1"));
        }

        let h = &self.spec.health;
        if h.startup_timeout.0 == 0 || h.startup_timeout.0 > super::policy::MAX_STARTUP_SECS {
            return Err(DocError::new("spec.health.startupTimeout", "between 1s and 3h"));
        }

        if h.stabilization_period.0 > super::policy::MAX_HOLD_SECS {
            return Err(DocError::new("spec.health.stabilizationPeriod", "at most 1h"));
        }

        if self.spec.traffic.drain_timeout.0 > super::policy::MAX_HOLD_SECS {
            return Err(DocError::new("spec.traffic.drainTimeout", "at most 1h"));
        }

        if s.approval.timeout.0 == 0 || s.approval.timeout.0 > 30 * 86_400 {
            return Err(DocError::new("spec.strategy.approval.timeout", "between 1s and 30d"));
        }

        if self.spec.rollback.retain_releases == 0 || self.spec.rollback.retain_releases > 500 {
            return Err(DocError::new("spec.rollback.retainReleases", "between 1 and 500"));
        }

        let batch = s.batch_size.unwrap_or(match s.replacement {
            Replacement::StartFirst => s.max_surge.max(1),
            Replacement::StopFirst => s.max_unavailable.max(1),
        });

        Ok(RolloutPolicy {
            strategy: s.kind,
            replacement: s.replacement,
            batch_size: batch,
            steps: s.steps.clone(),
            approval: s.approval.required,
            approval_timeout_secs: s.approval.timeout.0,
            allow_downtime: s.allow_downtime,
            startup_timeout_secs: h.startup_timeout.0,
            stabilization_secs: h.stabilization_period.0,
            drain_secs: self.spec.traffic.drain_timeout.0,
            auto_rollback: self.spec.rollback.automatic,
            rollback_declined: !self.spec.rollback.automatic,
            retain_releases: self.spec.rollback.retain_releases,
        })
    }
}
