//! What happens in Forge, in words (D-324): the feed behind the console's
//! Live events panel.
//!
//! One line per job, updated in place, and lines for what no job tells:
//! health changes, alerts, container exits, configuration changes, releases
//! received, certificates, updates and nodes that come and go. The feed
//! names things and people, never ids; it never carries a job's payload or
//! output, which can hold secrets. Every event names the resources a reader
//! must be able to view.

mod changes;
mod describe;
mod directory;
mod exits;
mod feed;
mod sources;

pub use describe::describes;
pub use directory::Directory;
pub use exits::ContainerExit;
pub use feed::{ActivityFeed, KEEP_DAYS, NodeChange};
pub use sources::Sources;
