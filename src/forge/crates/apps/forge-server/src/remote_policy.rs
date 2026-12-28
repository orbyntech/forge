//! Wires what people may do on nodes ([`forge_remote_policy`]).

use std::sync::Arc;

use forge_remote_policy::{Directory, LoginPolicy, LoginPorts};

use crate::platform::Platform;

/// Login grants over the platform's store.
pub(crate) fn logins(p: &Platform) -> Arc<LoginPolicy> {
    let store = Arc::new(p.store.clone());

    Arc::new(LoginPolicy::new(LoginPorts {
        grants: store.clone(),
        settings: store.clone(),
        resolver: store.clone(),
        facts: store,
        clock: p.clock.clone(),
    }))
}

/// Names for the lists people read.
pub(crate) fn directory(p: &Platform) -> Arc<Directory> {
    let store = Arc::new(p.store.clone());

    Arc::new(Directory {
        users: store.clone(),
        groups: store.clone(),
        servers: store.clone(),
        clusters: store.clone(),
        tenancy: store,
    })
}
