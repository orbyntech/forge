//! Swarm objects of a Swarm-mode service (D-171): its secrets and configs
//! resolved to their newest versions, and secret variables delivered as
//! Swarm secrets. Used by the `swarm.service` and `deploy.rollout` jobs.

use base64::Engine as _;
use forge_catalog::swarm::{ObjectData, SwarmOp};
use forge_catalog::swarm_stack::{ObjectKind, SwarmObject, newest};
use forge_core::{ClusterId, DomainError, DomainResult};

use forge_nodes::swarm::SwarmService;

fn invalid(msg: impl Into<String>) -> DomainError {
    DomainError::Invalid(msg.into())
}

/// The Forge name of the Swarm secret that carries secret variable `key`
/// of service `service` (`env-<first 8 of the id>-<key>`).
#[must_use]
pub fn env_object_name(service: &str, key: &str) -> String {
    let id: String =
        service.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>().to_ascii_lowercase();
    let key: String =
        key.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).take(38).collect();

    format!("env-{id}-{key}")
}

/// A version for a secret variable that changes exactly when its sealed
/// value does (the sealed text, not the value, is hashed: nothing about
/// the value can be learned from it).
#[must_use]
pub fn env_object_version(sealed: &str) -> u32 {
    let d = ring::digest::digest(&ring::digest::SHA256, sealed.as_bytes());
    let mut b = [0u8; 4];
    b.copy_from_slice(&d.as_ref()[..4]);

    u32::from_be_bytes(b) % 999_999_999 + 1
}

/// Resolves a Swarm service's secrets and configs to their newest Docker
/// versions, and, when the service delivers secret variables as files,
/// moves each such variable into a Swarm secret (`/run/secrets/<KEY>`, with
/// `<KEY>_FILE` naming it) so its value is not in the service spec (D-171).
pub async fn resolve_objects(
    swarm: &SwarmService,
    cluster: ClusterId,
    principal: &str,
    app: &forge_core::model::Service,
    def: &mut forge_catalog::swarm_service::ServiceDef,
) -> DomainResult<()> {
    use forge_catalog::swarm_service::{ObjectMount, SecretEnv};

    let wanted_env = def.settings.secret_env == SecretEnv::Files && app.env.iter().any(|e| e.secret);
    if def.settings.secrets.is_empty() && def.settings.configs.is_empty() && !wanted_env {
        return Ok(());
    }

    let list = |kind| async move {
        let v = swarm.run(cluster, principal, &SwarmOp::Objects { kind }).await?;
        serde_json::from_value::<Vec<SwarmObject>>(v).map_err(DomainError::internal)
    };
    let mut objects = Vec::new();

    for (kind, refs) in
        [(ObjectKind::Secret, def.settings.secrets.clone()), (ObjectKind::Config, def.settings.configs.clone())]
    {
        if refs.is_empty() {
            continue;
        }

        let latest = newest(&list(kind).await?);

        for r in refs {
            let version = latest.get(&r.name).ok_or_else(|| {
                invalid(format!(
                    "{} `{}` does not exist in this swarm; create it under Swarm → Secrets & configs",
                    kind.as_str(),
                    r.name
                ))
            })?;
            objects.push(ObjectMount {
                kind,
                docker_name: forge_catalog::swarm_stack::versioned(&r.name, *version),
                file: r.file(kind),
                uid: r.uid.clone(),
                gid: r.gid.clone(),
                mode: r.mode,
            });
        }
    }

    if wanted_env {
        for e in app.env.iter().filter(|e| e.secret) {
            let Some(pos) = def.env.iter().position(|(k, _)| *k == e.key) else { continue };
            let (key, value) = def.env.remove(pos);
            let name = env_object_name(&def.service_id, &key);
            let version = env_object_version(e.sealed.as_deref().unwrap_or_default());
            let data = ObjectData(base64::engine::general_purpose::STANDARD.encode(value.as_bytes()));
            let op = SwarmOp::ObjectCreate { kind: ObjectKind::Secret, name: name.clone(), version, data };
            swarm.run(cluster, principal, &op).await?;
            def.env.push((format!("{key}_FILE"), format!("/run/secrets/{key}")));
            objects.push(ObjectMount {
                kind: ObjectKind::Secret,
                docker_name: forge_catalog::swarm_stack::versioned(&name, version),
                file: key,
                uid: "0".into(),
                gid: "0".into(),
                mode: 0o444,
            });
        }
    }

    def.objects = objects;

    def.validate().map_err(invalid)
}

#[cfg(test)]
mod tests {
    use forge_catalog::swarm_stack::object_name_ok;

    use super::*;

    #[test]
    fn secret_variables_get_stable_names_and_versions() {
        let n = env_object_name("01900000-0000-7000-8000-000000000001", "DB_PASSWORD");
        assert_eq!(n, "env-01900000-db_password");
        assert!(object_name_ok(&n));
        assert!(object_name_ok(&env_object_name("01900000", &"K".repeat(200))));
        let v = env_object_version("sealed-a");
        assert_eq!(v, env_object_version("sealed-a"));
        assert_ne!(v, env_object_version("sealed-b"));
        assert!(v > 0);
    }
}
