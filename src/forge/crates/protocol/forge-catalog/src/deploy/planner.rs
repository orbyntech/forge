//! The planner: turns a policy and the state of a service's nodes into ordered steps.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Analysis, MAX_NODES, RolloutPolicy, Slot, Strategy};
use crate::apps::Runtime;

// ---- the planner ------------------------------------------------------------------

/// One node of the service as the planner sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanNode {
    pub server_id: String,
    pub name: String,
    pub online: bool,
    /// The copy serving now: `Some(Some(slot))`, `Some(None)` for the
    /// unslotted instance, `None` when nothing runs there yet.
    pub serving: Option<Option<Slot>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanInput {
    pub nodes: Vec<PlanNode>,
    pub policy: RolloutPolicy,
    pub runtime: Runtime,
    /// A Forge endpoint routes traffic to the service.
    pub routed: bool,
    /// The service publishes host ports (container) or declares a listen
    /// port (native service).
    pub has_ports: bool,
}

/// A copy of the service on one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub server_id: String,
    /// `None`: the unslotted instance.
    pub slot: Option<Slot>,
}

/// Traffic weight of one copy (0 = out of traffic).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weight {
    pub server_id: String,
    pub slot: Option<Slot>,
    pub weight: u32,
}

/// One step of a rollout. A step with several targets runs on them at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Step {
    /// Deploy the release into these copies (replacing what runs there).
    Start { targets: Vec<Target> },
    /// Wait until the copies are ready, then stay ready for the stabilization period.
    Gate { targets: Vec<Target> },
    /// Set traffic weights and re-apply the service's endpoints.
    Route { weights: Vec<Weight> },
    /// Hold (drain or a canary pause), then check the gates if any.
    Wait {
        secs: u64,
        why: String,
        #[serde(default)]
        analysis: Option<Analysis>,
    },
    /// Wait for an approval.
    Approve { reason: String },
    /// Stop and remove these copies.
    Stop { targets: Vec<Target> },
}

impl Step {
    /// One line for people.
    #[must_use]
    pub fn describe(&self, names: &BTreeMap<String, String>) -> String {
        let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_owned());
        let copies = |t: &[Target]| {
            t.iter()
                .map(|t| match t.slot {
                    Some(s) => format!("{} (slot {})", name(&t.server_id), s.as_str()),
                    None => name(&t.server_id),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };

        match self {
            Self::Start { targets } => format!("start the release on {}", copies(targets)),
            Self::Gate { targets } => format!("wait until {} is ready and stable", copies(targets)),
            Self::Route { weights } => {
                let w: Vec<String> = weights
                    .iter()
                    .map(|w| {
                        let slot = w.slot.map(|s| format!(" slot {}", s.as_str())).unwrap_or_default();
                        format!("{}{slot} {}%", name(&w.server_id), w.weight)
                    })
                    .collect();
                format!("route traffic: {}", w.join(", "))
            }
            Self::Wait { secs, why, .. } => format!("wait {secs}s ({why})"),
            Self::Approve { reason } => format!("wait for approval ({reason})"),
            Self::Stop { targets } => format!("stop {}", copies(targets)),
        }
    }

    /// Copies this step deploys.
    #[must_use]
    pub fn started(&self) -> &[Target] {
        match self {
            Self::Start { targets } => targets,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub strategy: Strategy,
    /// The release runs in the other slot while the old one serves.
    pub slotted: bool,
    pub steps: Vec<Step>,
    /// Requests fail while the plan runs.
    pub downtime: bool,
    /// What the plan does and why, for people.
    pub notes: Vec<String>,
    /// Where each node's release ends up.
    pub targets: Vec<Target>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanError(pub String);

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Plans a rollout. Refuses what cannot be done safely: offline nodes,
/// side-by-side copies nobody can reach, and downtime nobody accepted.
pub fn plan(input: &PlanInput) -> Result<Plan, PlanError> {
    let p = &input.policy;

    if input.nodes.is_empty() {
        return Err(PlanError("the service is not placed on any node".into()));
    }

    if input.nodes.len() > MAX_NODES {
        return Err(PlanError(format!("at most {MAX_NODES} nodes per deployment")));
    }

    let offline: Vec<&str> = input.nodes.iter().filter(|n| !n.online).map(|n| n.name.as_str()).collect();
    if !offline.is_empty() {
        return Err(PlanError(format!(
            "{} offline; bring {} back or change the placement",
            offline.join(", "),
            if offline.len() == 1 { "it" } else { "them" }
        )));
    }

    let mut notes = Vec::new();
    let slotted = p.slotted();
    if slotted && !input.routed {
        return Err(PlanError(if input.has_ports {
            format!(
                "{} starts the new release next to the old one on other host ports, which only a Forge endpoint \
                 routes to; no endpoint targets this service. Add one, or use replacement: stop-first or recreate",
                p.strategy.as_str()
            )
        } else {
            format!(
                "{} switches traffic between two copies, but the service has no ports and no endpoint; use recreate \
                 or rolling with replacement: stop-first",
                p.strategy.as_str()
            )
        }));
    }

    if slotted && input.runtime == Runtime::Systemd && input.has_ports {
        notes.push(
            "each copy gets its own port in $PORT (and listen_port): the service must listen on $PORT".to_owned(),
        );
    }

    let new_slot = |n: &PlanNode| -> Option<Slot> {
        if slotted {
            Some(match n.serving {
                Some(Some(s)) => s.other(),
                _ => Slot::A,
            })
        } else {
            n.serving.flatten()
        }
    };
    let targets: Vec<Target> =
        input.nodes.iter().map(|n| Target { server_id: n.server_id.clone(), slot: new_slot(n) }).collect();

    // Copies that serve now and are replaced by another slot.
    let old_of = |n: &PlanNode| -> Option<Target> {
        match n.serving {
            Some(s) if s != new_slot(n) => Some(Target { server_id: n.server_id.clone(), slot: s }),
            _ => None,
        }
    };
    let weights = |nodes: &[&PlanNode], new: u32| -> Vec<Weight> {
        let mut w = Vec::new();

        for n in nodes {
            w.push(Weight { server_id: n.server_id.clone(), slot: new_slot(n), weight: new });

            if let Some(o) = old_of(n) {
                w.push(Weight { server_id: o.server_id, slot: o.slot, weight: 100 - new });
            }
        }

        w
    };
    let target_of = |n: &PlanNode| Target { server_id: n.server_id.clone(), slot: new_slot(n) };
    let all: Vec<&PlanNode> = input.nodes.iter().collect();
    let batch = (p.batch_size.max(1) as usize).min(all.len());
    let mut steps = Vec::new();
    let drain = |why: &str| Step::Wait { secs: p.drain_secs, why: why.into(), analysis: None };
    let approve_first = |steps: &mut Vec<Step>| {
        if p.approval {
            steps.push(Step::Approve { reason: "before the new release takes traffic".into() });
        }
    };
    let mut downtime = false;

    match (p.strategy, slotted) {
        (Strategy::Recreate, _) => {
            downtime = all.iter().any(|n| n.serving.is_some());
            approve_first(&mut steps);
            let ts: Vec<Target> = all.iter().map(|n| target_of(n)).collect();
            steps.push(Step::Start { targets: ts.clone() });
            steps.push(Step::Gate { targets: ts });

            if input.routed {
                steps.push(Step::Route { weights: weights(&all, 100) });
            }

            notes.push("recreate replaces every copy at once: requests fail until the new release is up".into());
        }
        (Strategy::Rolling | Strategy::Manual, false) => {
            let deployed = all.iter().filter(|n| n.serving.is_some()).count();
            if deployed > 0 && batch >= deployed {
                if !p.allow_downtime {
                    return Err(PlanError(format!(
                        "stop-first with {} would take every running copy down at once; add a node, lower \
                         batchSize, use start-first behind an endpoint, or set strategy.allowDowntime: true",
                        if all.len() == 1 { "one node".to_owned() } else { format!("batches of {batch}") }
                    )));
                }

                downtime = true;
                notes.push("every running copy is replaced at once: requests fail meanwhile (allowDowntime)".into());
            }

            approve_first(&mut steps);

            for (i, chunk) in all.chunks(batch).enumerate() {
                if p.strategy == Strategy::Manual && !(i == 0 && p.approval) {
                    steps.push(Step::Approve { reason: format!("batch {}", i + 1) });
                }

                let ts: Vec<Target> = chunk.iter().map(|n| target_of(n)).collect();
                let running: Vec<&PlanNode> = chunk.iter().copied().filter(|n| n.serving.is_some()).collect();
                if input.routed && !running.is_empty() && all.len() > chunk.len() {
                    steps.push(Step::Route { weights: weights(&running, 0) });
                    steps.push(drain("in-flight requests finish"));
                }

                steps.push(Step::Start { targets: ts.clone() });
                steps.push(Step::Gate { targets: ts });

                if input.routed {
                    steps.push(Step::Route { weights: weights(chunk, 100) });
                }
            }
        }
        (Strategy::Rolling | Strategy::Manual, true) => {
            approve_first(&mut steps);

            for (i, chunk) in all.chunks(batch).enumerate() {
                if p.strategy == Strategy::Manual && !(i == 0 && p.approval) {
                    steps.push(Step::Approve { reason: format!("batch {}", i + 1) });
                }

                let ts: Vec<Target> = chunk.iter().map(|n| target_of(n)).collect();
                steps.push(Step::Start { targets: ts.clone() });
                steps.push(Step::Gate { targets: ts });
                steps.push(Step::Route { weights: weights(chunk, 100) });
                let old: Vec<Target> = chunk.iter().filter_map(|n| old_of(n)).collect();
                if !old.is_empty() {
                    steps.push(drain("the old copies finish their requests"));
                    steps.push(Step::Stop { targets: old });
                }
            }
        }
        (Strategy::BlueGreen, _) => {
            let ts: Vec<Target> = all.iter().map(|n| target_of(n)).collect();
            steps.push(Step::Start { targets: ts.clone() });
            steps.push(Step::Gate { targets: ts });
            approve_first(&mut steps);
            steps.push(Step::Route { weights: weights(&all, 100) });
            let old: Vec<Target> = all.iter().filter_map(|n| old_of(n)).collect();
            if !old.is_empty() {
                steps.push(drain("the old release finishes its requests"));
                steps.push(Step::Stop { targets: old });
            }

            notes.push("every node runs both releases until traffic switches at once".into());
        }
        (Strategy::Canary, _) => {
            let ts: Vec<Target> = all.iter().map(|n| target_of(n)).collect();
            steps.push(Step::Start { targets: ts.clone() });
            steps.push(Step::Gate { targets: ts });
            approve_first(&mut steps);
            let first_release = all.iter().all(|n| n.serving.is_none());

            for st in &p.steps {
                if first_release && st.weight < 100 {
                    // Nothing to compare with: the first release takes all traffic.
                    continue;
                }

                steps.push(Step::Route { weights: weights(&all, st.weight) });

                if st.pause.0 > 0 || st.analysis.is_some() {
                    steps.push(Step::Wait {
                        secs: st.pause.0,
                        why: format!("canary at {}%", st.weight),
                        analysis: st.analysis.clone(),
                    });
                }

                if st.approval {
                    steps.push(Step::Approve { reason: format!("canary at {}%", st.weight) });
                }
            }

            if p.steps.last().is_none_or(|s| s.weight < 100) || first_release {
                steps.push(Step::Route { weights: weights(&all, 100) });
            }

            let old: Vec<Target> = all.iter().filter_map(|n| old_of(n)).collect();
            if !old.is_empty() {
                steps.push(drain("the old release finishes its requests"));
                steps.push(Step::Stop { targets: old });
            }
        }
    }

    // Back-to-back routes become one: the later weight of a copy wins.
    steps.dedup_by(|later, earlier| match (earlier, later) {
        (Step::Route { weights: first }, Step::Route { weights: second }) => {
            for w in second.drain(..) {
                match first.iter_mut().find(|x| x.server_id == w.server_id && x.slot == w.slot) {
                    Some(x) => x.weight = w.weight,
                    None => first.push(w),
                }
            }

            true
        }
        _ => false,
    });

    if !input.routed && input.has_ports && !downtime {
        notes.push("no Forge endpoint routes to this service: clients reach each node directly".into());
    }

    Ok(Plan { strategy: p.strategy, slotted, steps, downtime, notes, targets })
}
