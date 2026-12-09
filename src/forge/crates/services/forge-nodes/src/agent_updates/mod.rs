//! Agent self-update (GitHub issue #4): single updates, batched rollouts
//! (canary first), the agent follow-up of a server update (D-098) and the
//! opt-in automatic updates inside a weekly window (D-071).

mod auto;
mod rollout;
mod service;
mod single;

pub use auto::{AUTO_KEY, AUTO_MFA_MAX_AGE_MS, AutoUpdate, AutoUpdateChange, auto_refusal};
pub use rollout::RolloutOrigin;
pub use service::{AgentUpdates, is_denial};
pub use single::UpdateRefused;

#[cfg(test)]
mod tests;
