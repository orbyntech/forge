//! Which Docker events a person asked for.

use serde_json::Value;

/// Narrows a node's event list. Empty fields keep everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventFilter {
    /// Actions such as `start`, `die` or `health_status`.
    pub actions: Vec<String>,
    /// A container's name, or the start of its id.
    pub container: Option<String>,
    /// Containers of the service called `container`, by full name; the
    /// slot copies of each (`<name>--a`) count too.
    pub service_containers: Vec<String>,
}

impl EventFilter {
    /// From query values: `event` is a comma-separated list.
    #[must_use]
    pub fn new(event: Option<&str>, container: Option<&str>) -> Self {
        let words = event.unwrap_or("").split(',').map(str::trim).filter(|w| !w.is_empty());

        Self {
            actions: words.map(str::to_owned).collect(),
            container: container.map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned),
            service_containers: Vec::new(),
        }
    }

    /// Also keeps the events of these containers, which belong to the
    /// service the person named.
    #[must_use]
    pub fn with_service_containers(mut self, names: Vec<String>) -> Self {
        self.service_containers = names;

        self
    }

    /// Whether `event`, as a node reports it, was asked for.
    /// `health_status` also matches Docker's `health_status: healthy`.
    #[must_use]
    pub fn keeps(&self, event: &Value) -> bool {
        let field = |k: &str| event.get(k).and_then(Value::as_str).unwrap_or("");
        let action = field("action");
        let kind = action.split_once(':').map_or(action, |(kind, _)| kind);

        let wanted = self.actions.is_empty() || self.actions.iter().any(|a| a == action || a == kind);

        let mine = self.container.as_deref().is_none_or(|c| {
            let name = field("name");
            let of_service = self.service_containers.iter().any(|s| is_copy_of(name, s));

            field("type") == "container" && (name == c || of_service || (c.len() >= 4 && id_matches(field("id"), c)))
        });

        wanted && mine
    }
}

/// Whether `name` is the container `service` or one of its slot copies.
fn is_copy_of(name: &str, service: &str) -> bool {
    name.strip_prefix(service).is_some_and(|rest| rest.is_empty() || rest.starts_with("--"))
}

/// A node reports the first 12 characters of an id; people paste any length.
fn id_matches(id: &str, asked: &str) -> bool {
    !id.is_empty() && (id.starts_with(asked) || asked.starts_with(id))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn events_are_narrowed_by_action_and_container() {
        let healthy =
            json!({ "type": "container", "action": "health_status: healthy", "name": "shop", "id": "0123456789ab" });
        let keeps = |event, container| EventFilter::new(event, container).keeps(&healthy);

        assert!(keeps(None, None));
        assert!(keeps(Some("start, health_status"), None));
        assert!(!keeps(Some("start,die"), None));
        assert!(keeps(None, Some("shop")));
        assert!(!keeps(None, Some("sho")), "a name is matched whole");
        assert!(keeps(None, Some("01234")) && keeps(None, Some("0123456789abcdef")));

        let copy =
            json!({ "type": "container", "action": "die", "name": "forge-app-prod-shop--b", "id": "ba9876543210" });
        let other =
            json!({ "type": "container", "action": "die", "name": "forge-app-prod-shop-api", "id": "ba9876543211" });
        let shop = EventFilter::new(None, Some("shop")).with_service_containers(vec!["forge-app-prod-shop".into()]);
        assert!(shop.keeps(&healthy) && shop.keeps(&copy), "the service's containers match by its name");
        assert!(!shop.keeps(&other), "another service with a longer name does not");

        let pull = json!({ "type": "image", "action": "pull", "name": "shop" });
        assert!(!EventFilter::new(None, Some("shop")).keeps(&pull));
    }
}
