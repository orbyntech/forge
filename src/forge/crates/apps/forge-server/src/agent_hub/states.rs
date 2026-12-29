//! Records what a node says about what runs on it: compose containers, every
//! other container, and the services of installed packages (D-172, D-177,
//! D-352). The service list, the default health checks and the alert rules
//! read the result.

use forge_core::ServerId;
use forge_proto::messages::Heartbeat;
use forge_proto::package_states::PackageState;
use forge_stacks::stack_states::{StatePorts, ingest};

use crate::state::AppState;

/// The states one heartbeat carries.
#[derive(Debug, Default)]
pub struct ReportedStates {
    /// The node's compose containers, by stack.
    pub stacks: Option<String>,
    /// The node's other containers, and whether the list names every one.
    pub containers: Option<(String, bool)>,
    pub packages: Option<Vec<PackageState>>,
}

impl ReportedStates {
    /// Takes the states out of a heartbeat; `None` when it has none.
    pub(super) fn take(hb: &mut Heartbeat) -> Option<Self> {
        let seen = Self {
            stacks: hb.stack_states.take().map(|s| s.states_json),
            containers: hb.app_states.take().map(|s| (s.states_json, s.names)),
            packages: hb.package_states.take().map(|s| s.packages),
        };

        (seen.stacks.is_some() || seen.containers.is_some() || seen.packages.is_some()).then_some(seen)
    }
}

/// Records `seen`. Failures are logged by each part: a heartbeat never fails
/// on them, and the agent repeats its lists every minute.
pub async fn record(state: &AppState, server: ServerId, seen: ReportedStates) {
    let checks = &state.health_area.ingest;

    // Stored rows and names follow compose containers between deploys (D-172).
    if let Some(json) = seen.stacks {
        let ports = StatePorts {
            stacks: &state.store,
            tenancy: &state.store,
            services: &state.store,
            clock: state.clock.as_ref(),
        };
        let pushed = ingest(ports, server, &json).await;
        checks.observe_containers(server, &pushed.services).await;

        if pushed.changed {
            state.nodes.names.poke();
        }
    }

    // The reconciler records state and drift of service containers (D-177).
    if let Some((json, names)) = seen.containers {
        let adopted = state.reconciler.observe_node(server, &json, names).await;
        checks.observe_containers(server, &adopted).await;

        // Only a list of every container says that one is gone.
        if names {
            state.nodes.package_states.observe_containers(server, &json).await;
        }
    }

    if let Some(packages) = seen.packages {
        state.nodes.package_states.observe(server, &packages).await;
    }
}
