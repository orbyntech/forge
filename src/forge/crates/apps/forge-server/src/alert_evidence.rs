//! Wires what alert rules read: the evaluator and the coverage of a rule
//! look at the same evidence.

use std::sync::Arc;
use std::time::Duration;

use forge_alerts::alerting::ControlPlaneSource;

use crate::platform::Platform;

/// The evidence behind every subject, over this server's store.
pub(crate) fn source(p: &Platform) -> ControlPlaneSource {
    let store = Arc::new(p.store.clone());

    ControlPlaneSource {
        servers: store.clone(),
        services: store.clone(),
        installations: store.clone(),
        update_notices: store.clone(),
        certificates: store.clone(),
        observations: store.clone(),
        tag_watch: Arc::new(crate::tag_watch::TagWatchEvidence { settings: store }),
        clock: p.clock.clone(),
        interval: Duration::from_millis(p.config.alerts.evaluate_interval_ms),
    }
}
