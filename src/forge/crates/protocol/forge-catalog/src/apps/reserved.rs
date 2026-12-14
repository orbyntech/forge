//! Host ports a service may not take because the agent holds them on every
//! node ([`forge_core::reserved_ports`]). Checked when a service is saved
//! and again before a deploy, apart from [`AppSpec::validate`]: a stored
//! spec that takes one must still stop, report and remove.

use forge_core::reserved_ports::{PortProtocol, PortUse, ReservedPortError, reserved};

use super::*;

impl AppSpec {
    /// Refuses a spec that publishes a host port the agent holds (any bind
    /// address: the agent binds loopback and the bridge gateway, which a
    /// wildcard publish overlaps) or a native service listening on one.
    pub fn check_reserved_ports(&self) -> Result<(), ReservedPortError> {
        if let Some(port) = self.listen_port
            && let Some(r) = reserved(port, PortProtocol::Tcp)
        {
            return Err(ReservedPortError { reserved: r, used: PortUse::Listened });
        }

        for entry in &self.ports {
            let Some(p) = crate::names::published_port(entry) else { continue };
            let Some(protocol) = PortProtocol::from_name(&p.proto) else { continue };

            if let Some(r) = reserved(p.port, protocol) {
                return Err(ReservedPortError { reserved: r, used: PortUse::Published });
            }
        }

        Ok(())
    }
}
