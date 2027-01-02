//! Names of services, environments, projects and nodes in a log search.
//!
//! The log store only knows ids. `@Service = 'api'` therefore becomes the
//! ids of the services with that name, out of those the caller may read, so
//! a name can neither widen a search nor tell whether a hidden one exists.

use forge_core::log_filter::{LogExpr, PlaceKind, Test};
use forge_core::{ServerId, ServiceId};

/// A service the caller may read, with the names of its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServicePlace {
    pub id: ServiceId,
    pub name: String,
    pub environment: Option<String>,
    pub project: Option<String>,
}

/// What names in a search can stand for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    pub services: Vec<ServicePlace>,
    pub nodes: Vec<(ServerId, String)>,
}

impl Places {
    /// `expr` with every name replaced by the ids it stands for.
    #[must_use]
    pub fn resolve(&self, expr: LogExpr) -> LogExpr {
        expr.resolve_places(&|kind, test| match kind {
            PlaceKind::Service => self.services_where(test, |s| Some(&s.name)),
            PlaceKind::Environment => self.services_where(test, |s| s.environment.as_deref()),
            PlaceKind::Project => self.services_where(test, |s| s.project.as_deref()),
            PlaceKind::Node => {
                LogExpr::Nodes(self.nodes.iter().filter(|(_, n)| test.matches(Some(n))).map(|(id, _)| *id).collect())
            }
        })
    }

    /// The name of `kind` that `id` stands for; text that is no id is its own
    /// name, and an unknown id has none.
    #[must_use]
    pub fn name_of(&self, kind: PlaceKind, id: &str) -> Option<String> {
        if kind == PlaceKind::Node {
            let Ok(id) = id.parse::<ServerId>() else { return Some(id.to_owned()) };
            return self.nodes.iter().find(|(n, _)| *n == id).map(|(_, name)| name.clone());
        }

        let Ok(id) = id.parse::<ServiceId>() else { return Some(id.to_owned()) };
        let place = self.services.iter().find(|s| s.id == id)?;

        match kind {
            PlaceKind::Service | PlaceKind::Node => Some(place.name.clone()),
            PlaceKind::Environment => place.environment.clone(),
            PlaceKind::Project => place.project.clone(),
        }
    }

    fn services_where(&self, test: &Test, name: impl Fn(&ServicePlace) -> Option<&str>) -> LogExpr {
        LogExpr::Services(self.services.iter().filter(|s| test.matches(name(s))).map(|s| s.id).collect())
    }
}

#[cfg(test)]
mod tests {
    use forge_core::Timestamp;
    use forge_core::log_filter::{ReaderClock, parse};

    use super::*;

    #[test]
    fn names_become_the_ids_the_caller_may_read() {
        let place = |name: &str, environment: &str| ServicePlace {
            id: ServiceId::new(),
            name: name.into(),
            environment: Some(environment.into()),
            project: None,
        };
        let node = ServerId::new();
        let places = Places {
            services: vec![place("api", "staging"), place("api", "production"), place("web", "staging")],
            nodes: vec![(node, "lab-a".into())],
        };
        let ids = |list: &[usize]| LogExpr::Services(list.iter().map(|i| places.services[*i].id).collect());
        let resolve = |q: &str| places.resolve(parse(q, ReaderClock::utc(Timestamp(0))).unwrap().unwrap());

        assert_eq!(resolve("@Service = 'API'"), ids(&[0, 1]));
        assert_eq!(
            resolve("@Service = 'api' AND @Environment = 'staging'"),
            LogExpr::All(vec![ids(&[0, 1]), ids(&[0, 2])])
        );
        assert_eq!(resolve("@Service LIKE 'w%'"), ids(&[2]));
        assert_eq!(resolve("@Service = 'hidden'"), ids(&[]));
        assert_eq!(resolve("@Project IS NULL"), LogExpr::Not(Box::new(ids(&[]))));
        assert_eq!(resolve("@Node = 'lab-a'"), LogExpr::Nodes(vec![node]));
    }
}
