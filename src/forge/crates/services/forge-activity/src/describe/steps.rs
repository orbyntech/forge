//! Job steps and rollout stages in words.

use forge_core::deploy::Deployment;
use serde_json::Value;

/// A job step in words.
pub(crate) fn step_label(step: &str) -> String {
    let known = match step {
        "dispatch" => "Sending to the node",
        "await_result" | "run" => "Waiting for the node",
        "record" => "Saving the result",
        "prepare" => "Preparing",
        "apply" => "Applying",
        "converge" => "Waiting for all tasks",
        "rollout" | "roll" | "next" => "Rolling out",
        "finalize" => "Finishing",
        "connect" => "Connecting",
        "install" => "Installing",
        "await_online" => "Waiting for the node to come online",
        "cleanup" => "Cleaning up",
        "send" => "Sending the update",
        "await" => "Waiting for the new version",
        "sign" => "Signing the certificate",
        "verify" => "Checking",
        "remove" | "forget" => "Removing",
        "membership" => "Changing the swarm",
        _ => "",
    };

    if known.is_empty() { sentence(&step.replace('_', " ")) } else { known.to_owned() }
}

/// The stage a rollout is in. The plan tags its steps `op`, or `step` on
/// Docker Swarm.
pub(crate) fn rollout_stage(d: &Deployment) -> Option<&'static str> {
    let step = d.plan.get("steps")?.get(usize::try_from(d.step).ok()?)?;
    let name = step.get("op").or_else(|| step.get("step")).and_then(Value::as_str)?;

    Some(match name {
        "start" | "deploy" => "Starting the new version",
        "gate" => "Health check",
        "route" => "Switching traffic",
        "wait" => "Watching the new version",
        "approve" => "Waiting for approval",
        "scale" => "Scaling",
        "stop" => "Stopping the old version",
        _ => return None,
    })
}

/// `s` with a capital first letter.
pub(crate) fn sentence(s: &str) -> String {
    let mut c = s.chars();

    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}
