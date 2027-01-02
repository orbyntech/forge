//! Containers that ended without anybody stopping them.

use forge_core::activity::{ActivityCategory, ActivitySeverity as Severity, ActivitySource};
use forge_core::{EntityRef, ServerId, Timestamp};

use crate::directory::Place;
use crate::feed::{ActivityFeed, plain};

const HOUR_MS: i64 = 3_600_000;
/// Longest container name shown.
const MAX_NAME: usize = 128;

/// One exit as the node reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerExit {
    pub name: String,
    /// Label `forge.app`: `<environment>/<service>`, or empty.
    pub app: String,
    /// Label `forge.stack`: `<environment>/<stack>`, or empty.
    pub stack: String,
    pub exit_code: i64,
    pub out_of_memory: bool,
    /// Docker started it again.
    pub restarted: bool,
    pub at: Timestamp,
}

impl ActivityFeed {
    /// Reports exits on `server`, oldest first. One line per container and
    /// hour, counted: a container in a crash loop does not fill the panel.
    pub async fn container_exits(&self, server: ServerId, exits: Vec<ContainerExit>, now: Timestamp) {
        for mut e in exits {
            // The node's clock is not trusted further than the present.
            e.at = Timestamp(e.at.0.min(now.0));
            e.name = e.name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();

            let id = format!("exit:{server}:{}:{}", e.name, e.at.0 / HOUR_MS);
            let before = match self.stored(&id).await {
                Ok(b) => b,
                Err(err) => {
                    tracing::warn!(error = %err, "reading a container's earlier exits failed");
                    None
                }
            };

            // Sent again after a heartbeat whose answer was lost.
            if before.as_ref().is_some_and(|b| b.at >= e.at) {
                continue;
            }

            let seen = match before.map(|b| b.source) {
                Some(ActivitySource::Activity { count }) => count.unwrap_or(1),
                _ => 0,
            };

            self.container_exit(server, &e, id, seen.saturating_add(1)).await;
        }
    }

    async fn container_exit(&self, server: ServerId, e: &ContainerExit, id: String, count: u32) {
        let dir = &self.directory;
        let mut place = Place { visible_to: vec![EntityRef::server(server)], ..Place::default() };
        dir.at_node(&mut place, server).await;
        let owned = dir.at_label(&mut place, server, &e.app, &e.stack).await
            || (e.app.is_empty() && e.stack.is_empty() && dir.at_adopted(&mut place, server, &e.name).await);

        if owned {
            // Who may view the service sees its exits, on any node.
            place.visible_to.remove(0);
        } else if !e.app.is_empty() || !e.stack.is_empty() {
            // Something of Forge that it does not know any more.
            place.visible_to.push(EntityRef::platform());
        }

        let named = place.service.as_ref().map_or_else(|| format!("Container {}", e.name), |s| s.name.clone());
        let mut detail = format!("exit code {}", e.exit_code);

        if e.out_of_memory {
            detail.push_str(", out of memory");
        }

        if count > 1 {
            detail.push_str(&format!(", {count} times within an hour"));
        }

        let a = forge_core::activity::Activity {
            severity: if e.exit_code == 0 && !e.out_of_memory { Severity::Warning } else { Severity::Failure },
            detail: Some(detail),
            service: place.service,
            stack: place.stack,
            node: place.node,
            environment: place.environment,
            source: ActivitySource::Activity { count: Some(count) },
            visible_to: place.visible_to,
            ..plain(
                id,
                e.at,
                ActivityCategory::Container,
                format!("{named} {}", if e.restarted { "exited and was restarted" } else { "exited" }),
            )
        };

        self.put(a).await;
    }
}
