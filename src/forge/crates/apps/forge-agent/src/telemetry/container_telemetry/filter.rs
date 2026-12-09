//! Which containers are followed and whose logs are collected.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Whether the exclude list leaves a container out: an entry `key=value`
/// matches a label, any other entry the container's name.
#[must_use]
pub fn excluded(name: &str, labels: &HashMap<String, String>, exclude: &[String]) -> bool {
    exclude.iter().any(|e| match e.split_once('=') {
        Some((k, v)) => labels.get(k).is_some_and(|l| l == v),
        None => e == name,
    })
}

/// The services whose logs are collected.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LogSet {
    /// `forge.app` labels.
    apps: HashSet<String>,
    /// Adopted container name to the `forge.app` label its lines get.
    adopted: HashMap<String, String>,
}

/// The services whose logs are collected; `None` collects the logs of
/// everything.
pub type LogApps = Option<Arc<LogSet>>;

/// Whether `s` can be a label or name: 1 to 256 bytes, no control characters.
fn usable(s: &str) -> bool {
    !s.is_empty() && s.len() <= forge_proto::messages::MAX_CONTAINER_FIELD_BYTES && !s.chars().any(char::is_control)
}

/// [`LogApps`] from the request. Unusable entries are dropped (they could
/// match nothing) and the lists are bounded, so a bad entry never stops
/// the collection of metrics and other logs.
#[must_use]
pub fn log_apps(list: Option<&[String]>, adopted: &BTreeMap<String, String>) -> LogApps {
    use forge_proto::messages::MAX_LOG_APPS;

    let list = list?;
    let apps = list.iter().filter(|a| usable(a)).take(MAX_LOG_APPS).cloned().collect();
    let adopted = adopted
        .iter()
        .filter(|(c, a)| usable(c) && usable(a))
        .take(MAX_LOG_APPS)
        .map(|(c, a)| (c.clone(), a.clone()))
        .collect();

    Some(Arc::new(LogSet { apps, adopted }))
}

/// Whether the logs of the service labelled `app` are collected. A
/// container without a `forge.app` label (`app` empty) is collected only
/// when there is no list.
#[must_use]
pub fn logs_wanted(app: &str, apps: &LogApps) -> bool {
    apps.as_ref().is_none_or(|a| !app.is_empty() && a.apps.contains(app))
}

/// The `forge.app` label an adopted container's lines get, by its name.
#[must_use]
pub fn adopted_app<'a>(name: &str, apps: &'a LogApps) -> Option<&'a str> {
    apps.as_ref()?.adopted.get(name).map(String::as_str)
}
