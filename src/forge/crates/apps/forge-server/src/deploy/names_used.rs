//! Services that call another one by its container name (D-314). The first
//! release that runs side by side replaces `forge-app-<env>-<service>` with
//! a copy named `…--a`, so that name stops resolving.

use forge_catalog::deploy::Slot;
use forge_core::model::{InstanceStatus, Service};
use forge_core::{DomainResult, ServiceId};
use serde_json::Value;

use super::{DeployService, Prepared, release_app};

/// A service that names the container, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameUse {
    pub service: ServiceId,
    pub name: String,
    /// The variables (or `command`, `entrypoint`) that hold the name.
    pub places: Vec<String>,
}

/// Who still uses the container name a release takes away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameUses {
    pub container: String,
    pub used_by: Vec<NameUse>,
}

impl NameUses {
    /// Why the release is refused. Services for which `visible` is false
    /// are counted, not named.
    #[must_use]
    pub fn refusal(&self, visible: impl Fn(ServiceId) -> bool) -> String {
        let (seen, hidden): (Vec<&NameUse>, Vec<&NameUse>) = self.used_by.iter().partition(|u| visible(u.service));
        let mut who: Vec<String> = seen.iter().map(|u| format!("{} ({})", u.name, u.places.join(", "))).collect();

        if !hidden.is_empty() {
            who.push(format!("{} you cannot see", hidden.len()));
        }

        format!(
            "the first side-by-side release takes the container name `{}` away, and other services still use it: {}. \
             Point them at an endpoint name first, or confirm the change (`--allow-name-change` in the CLI)",
            self.container,
            who.join(", ")
        )
    }
}

/// Whether `text` holds `name` as a whole name: `forge-app-x-api` is not in
/// `forge-app-x-api-v2`.
fn holds(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');

    text.match_indices(name).any(|(at, _)| !text[..at].ends_with(part) && !text[at + name.len()..].starts_with(part))
}

/// Where `app` holds `name`. Sealed values are not read.
fn places(app: &Service, name: &str) -> Vec<String> {
    let vars = app.env.iter().filter(|e| e.value.as_deref().is_some_and(|v| holds(v, name))).map(|e| e.key.clone());
    let fields = ["command", "entrypoint"]
        .into_iter()
        .filter(|f| app.spec.get(f).and_then(Value::as_str).is_some_and(|v| holds(v, name)))
        .map(str::to_owned);

    vars.chain(fields).collect()
}

impl DeployService {
    /// The services that name the container `p` takes away; `None` when it
    /// takes none away (not side by side, not a container, not the first
    /// time) or nobody names it.
    pub async fn name_uses(&self, p: &Prepared) -> DomainResult<Option<NameUses>> {
        if p.is_new || !p.plan.slotted || p.swarm.is_some() {
            return Ok(None);
        }

        let app = release_app(&p.app, &p.release);
        if app.runtime != forge_core::model::Runtime::Container {
            return Ok(None);
        }

        // It runs under its own name only until its first side-by-side release.
        let slotted = self.deploys.list_slots(app.id).await?.iter().any(|s| Slot::parse(&s.slot).is_some());
        let runs = self.apps.list_instances(app.id).await?.iter().any(|i| i.status != InstanceStatus::Pending);

        if slotted || !runs {
            return Ok(None);
        }

        let Some(env) = app.spec["environment"].as_str() else { return Ok(None) };
        let container = format!("forge-app-{env}-{}", app.name);
        let used_by: Vec<NameUse> = self
            .apps
            .list_services(None)
            .await?
            .iter()
            .filter(|a| a.workspace_id == app.workspace_id && a.id != app.id)
            .map(|a| NameUse { service: a.id, name: a.name.clone(), places: places(a, &container) })
            .filter(|u| !u.places.is_empty())
            .collect();

        Ok((!used_by.is_empty()).then_some(NameUses { container, used_by }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_counts_only_as_a_whole() {
        let name = "forge-app-staging-api";

        for yes in ["forge-app-staging-api", "http://forge-app-staging-api:8080/v1", "a,forge-app-staging-api.x"] {
            assert!(holds(yes, name), "{yes}");
        }

        for no in ["forge-app-staging-api-v2", "forge-app-staging-api--a", "my-forge-app-staging-api", "api", ""] {
            assert!(!holds(no, name), "{no}");
        }
    }

    #[test]
    fn a_refusal_names_only_what_the_caller_may_see() {
        let (ui, worker) = (ServiceId::new(), ServiceId::new());
        let used = |service, name: &str| NameUse { service, name: name.into(), places: vec!["API_URL".into()] };
        let u = NameUses { container: "forge-app-s-api".into(), used_by: vec![used(ui, "ui"), used(worker, "worker")] };
        let text = u.refusal(|id| id == ui);

        assert!(text.contains("ui (API_URL), 1 you cannot see"), "{text}");
        assert!(!text.contains("worker"), "{text}");
    }
}
