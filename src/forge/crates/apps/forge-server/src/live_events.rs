//! Wires the feed behind the console's Live events panel (D-324).

use std::sync::Arc;

use forge_activity::{ActivityFeed, ContainerExit, Directory, Sources};
use forge_core::Timestamp;

use crate::platform::Platform;

pub(crate) fn feed(p: &Platform) -> Arc<ActivityFeed> {
    let store = Arc::new(p.store.clone());
    let sources = Sources {
        health: store.clone(),
        alarms: store.clone(),
        changes: store.clone(),
        audit: store.clone(),
        installations: store.clone(),
        notices: store.clone(),
        cursors: store.clone(),
    };
    let directory = Directory {
        servers: store.clone(),
        services: store.clone(),
        stacks: store.clone(),
        tenancy: store.clone(),
        clusters: store.clone(),
        users: store.clone(),
        deployments: store.clone(),
    };

    Arc::new(ActivityFeed::new(store.clone(), (p.jobs.clone(), store), sources, directory, p.clock.clone()))
}

/// The exits of a heartbeat, at most as many as a node may send.
pub(crate) fn exits(sent: &[forge_proto::messages::ContainerExit]) -> Vec<ContainerExit> {
    sent.iter()
        .take(forge_proto::messages::MAX_CONTAINER_EXITS)
        .map(|e| ContainerExit {
            name: e.name.clone(),
            app: e.app.clone(),
            stack: e.stack.clone(),
            exit_code: e.exit_code,
            out_of_memory: e.out_of_memory,
            restarted: e.restarted,
            at: Timestamp(e.at_ms),
        })
        .collect()
}
