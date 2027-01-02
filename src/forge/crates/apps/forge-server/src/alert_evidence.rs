//! Wires what alert rules read: the evaluator and the coverage of a rule
//! look at the same evidence.

use std::sync::Arc;
use std::time::Duration;

use forge_alerts::alerting::ControlPlaneSource;
use forge_alerts::certificates::WatchedCertificates;

use crate::platform::Platform;

/// The certificates alert rules can watch.
pub(crate) fn certificates(store: &forge_store::Store) -> WatchedCertificates {
    let store = Arc::new(store.clone());

    WatchedCertificates { uploaded: store.clone(), sites: store.clone(), servers: store }
}

/// The evidence behind every subject, over this server's store.
pub(crate) fn source(p: &Platform) -> ControlPlaneSource {
    let store = Arc::new(p.store.clone());

    ControlPlaneSource {
        servers: store.clone(),
        services: store.clone(),
        installations: store.clone(),
        update_notices: store.clone(),
        certificates: certificates(&p.store),
        observations: store.clone(),
        rollouts: store.clone(),
        tag_watch: Arc::new(crate::tag_watch::TagWatchEvidence { settings: store }),
        clock: p.clock.clone(),
        interval: Duration::from_millis(p.config.alerts.evaluate_interval_ms),
    }
}
