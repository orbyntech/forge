//! A single-container service as a compose stack (issue #88, D-194).
//!
//! The compose file references every variable as `${KEY}`; the values,
//! sealed ones included, go into the stack's sealed `.env` on the server,
//! so they never pass through a client. Nothing is deployed and the
//! service is left as it is: the operator deploys the stack, then removes
//! the service.

use std::collections::BTreeMap;

use forge_catalog::compose_native;
use forge_core::model::Service;
use forge_core::{DomainError, DomainResult};
use forge_secrets::Envelope;
use serde_json::{Value, json};

/// The compose document and `.env` of `app`'s stack, named `stack`.
pub fn stack_of(app: &Service, envelope: &Envelope, stack: &str) -> DomainResult<(String, BTreeMap<String, String>)> {
    if app.spec.get("swarm").is_some_and(|v| !v.is_null()) {
        return Err(DomainError::Invalid("a Swarm service cannot become a compose stack".into()));
    }

    let mut env = BTreeMap::new();

    for e in &app.env {
        let value = match (&e.sealed, e.secret) {
            (Some(sealed), true) => {
                let plain = envelope
                    .open(sealed, &crate::jobs::app::env_aad(app.id, &e.key))
                    .map_err(|_| DomainError::internal("cannot unseal a variable of the service"))?;
                String::from_utf8(plain).map_err(|_| DomainError::Invalid(format!("`{}` is not text", e.key)))?
            }
            _ => e.value.clone().unwrap_or_default(),
        };

        env.insert(e.key.clone(), value);
    }

    // Every variable by reference: the values live only in the sealed `.env`.
    let refs: Vec<(String, String)> = env.keys().map(|k| (k.clone(), format!("${{{k}}}"))).collect();
    let entry = compose_native::from_stored(stack, &app.runtime, &app.spec, refs).map_err(DomainError::Invalid)?;
    let service = compose_native::compose_service(&entry).map_err(DomainError::Invalid)?;
    let doc = json!({ "services": { stack: service } });

    Ok((forge_catalog::stacks::to_yaml(&doc), env))
}

/// What the audit log keeps of a conversion: names, never values.
#[must_use]
pub fn audit_detail(app: &Service, stack: &str, env: &BTreeMap<String, String>) -> Value {
    json!({
        "service": app.name,
        "stack": stack,
        "variables": env.keys().collect::<Vec<_>>(),
        "sealed": app.env.iter().filter(|e| e.secret).map(|e| &e.key).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: test fixtures
mod tests {
    use std::sync::Arc;

    use forge_core::model::EnvVar;
    use forge_core::{EnvironmentId, Principal, ServiceId, Timestamp, UserId, WorkspaceId};
    use forge_secrets::LocalKeyProvider;

    use super::*;

    #[test]
    fn variables_move_into_the_sealed_env_by_reference() {
        let envelope = Envelope::new(Arc::new(LocalKeyProvider::from_bytes(&[9; 32]).unwrap()));
        let id = ServiceId::new();
        let sealed = envelope.seal(b"s3cret-value", &crate::jobs::app::env_aad(id, "API_KEY")).unwrap();
        let app = Service {
            id,
            workspace_id: WorkspaceId::new(),
            environment_id: EnvironmentId::new(),
            name: "api".into(),
            runtime: "container".into(),
            spec: json!({ "image": "ghcr.io/acme/api:1.2", "ports": ["8080:8080"], "restart": true }),
            env: vec![
                EnvVar { key: "MODE".into(), value: Some("prod".into()), secret: false, sealed: None },
                EnvVar { key: "API_KEY".into(), value: None, secret: true, sealed: Some(sealed) },
            ],
            created_by: Principal::User(UserId::new()),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
            version: 1,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        };

        let (yaml, env) = stack_of(&app, &envelope, "api").unwrap();
        assert_eq!(env.get("API_KEY").map(String::as_str), Some("s3cret-value"));
        assert_eq!(env.get("MODE").map(String::as_str), Some("prod"));
        assert!(!yaml.contains("s3cret") && !yaml.contains("prod"), "values stay out of the compose file: {yaml}");
        assert!(yaml.contains("${API_KEY}") && yaml.contains("ghcr.io/acme/api:1.2"), "{yaml}");
        assert!(!yaml.contains("x-forge"), "{yaml}");

        let detail = audit_detail(&app, "api", &env).to_string();
        assert!(!detail.contains("s3cret"), "the audit names keys only");
    }
}
