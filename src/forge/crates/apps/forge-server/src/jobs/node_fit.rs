//! A deploy checks that the node has what the service names, and puts the
//! node's cluster network address into its ports (D-331).

use forge_catalog::AppSpec;
use forge_core::ServerId;
use forge_jobs::StepError;
use forge_nodes::node_fit::Needs;

use super::AppJob;

impl AppJob {
    /// Refuses a deploy to a node without the Docker networks or addresses
    /// `needs` lists.
    pub(super) async fn require_fit(&self, needs: &Needs, server: ServerId, principal: &str) -> Result<(), StepError> {
        if needs.is_empty() {
            return Ok(());
        }

        let gaps = self.fit.gaps(server, principal, needs).await.map_err(|e| StepError::Retryable(e.to_string()))?;

        if gaps.is_empty() {
            return Ok(());
        }

        let name = self.fit.name(server).await.map_err(|e| StepError::Retryable(e.to_string()))?;
        let lines: Vec<String> = gaps.iter().map(|g| g.message(&name)).collect();

        Err(StepError::Fatal(lines.join("; ")))
    }

    /// Replaces the `mesh:` ports of `spec` with `server`'s own address.
    pub(super) async fn bind_mesh_ports(&self, spec: &mut AppSpec, server: ServerId) -> Result<(), StepError> {
        if spec.wants_mesh_address() {
            let address = self.fit.mesh_address(server).await.map_err(|e| StepError::Retryable(e.to_string()))?;
            spec.bind_mesh_ports(address);
        }

        Ok(())
    }
}
