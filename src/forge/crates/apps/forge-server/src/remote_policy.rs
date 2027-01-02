//! Wires what people may do on nodes ([`forge_remote_policy`]).

use std::sync::Arc;

use forge_authz::windows::Hours;
use forge_remote_policy::rules::{RulePolicy, RulePorts};
use forge_remote_policy::{ApprovalPorts, Approvals, Directory, LoginPolicy, LoginPorts};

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

/// The rules for commands and shells.
pub(crate) fn rules(p: &Platform) -> Arc<RulePolicy> {
    let store = Arc::new(p.store.clone());

    Arc::new(RulePolicy::new(RulePorts {
        rules: store.clone(),
        resolver: store.clone(),
        tenancy: store.clone(),
        groups: store.clone(),
        environments: store,
        logins: logins(p),
        calendar: Arc::new(Hours),
        clock: p.clock.clone(),
    }))
}

/// Requests, decisions and break-glass, with their alarms.
pub(crate) fn approvals(p: &Platform) -> Arc<Approvals> {
    let store = Arc::new(p.store.clone());

    Arc::new(Approvals::new(ApprovalPorts {
        requests: store.clone(),
        groups: store.clone(),
        settings: store,
        alarms: Arc::new(crate::command_log::rules(p)),
        names: directory(p),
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
