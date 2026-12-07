//! Per-area state (refactor step S4): each product area's handlers take the
//! state of their own area through Axum's `FromRef`, so a handler reaches
//! only what its area holds. `Services` keeps one field per area.

mod access;
mod admin;
mod connectors;
mod files;
mod health;
mod ingress;
mod nodes;
mod remote;
mod sign_in;
mod stacks;
mod telemetry;
mod tenancy;
mod workloads;

pub use access::{Access, AccessHandles, AccessState};
pub use admin::{AdminArea, AdminState};
pub use connectors::{ConnectorsArea, ConnectorsState};
pub use files::{FilesArea, FilesState};
pub use health::{HealthArea, HealthState};
pub use ingress::{IngressArea, IngressState};
pub use nodes::{NodesArea, NodesState};
pub use remote::{Remote, RemoteState};
pub use sign_in::{SignIn, SignInHandles, SignInState};
pub use stacks::{StacksArea, StacksState};
pub use telemetry::{TelemetryArea, TelemetryState};
pub use tenancy::{TenancyArea, TenancyState};
pub use workloads::{WorkloadsArea, WorkloadsState};
