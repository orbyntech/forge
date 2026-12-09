//! Stacks (D-208): Compose stacks and their planning, stack documents
//! (`forge.deploy.yaml`), the container states agents push, Swarm stacks with
//! their secrets, configs and networks, and the stack jobs. Handlers live in
//! `forge-server`; this crate reaches storage and nodes only through ports.

pub mod jobs;
pub mod stack_apply;
pub mod stack_plans;
pub mod stack_states;
pub mod stacks;
pub mod swarm_stacks;
