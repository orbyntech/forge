//! Host ports the Forge agent itself listens on, on every node. The agent
//! binds them on loopback, the Docker bridge gateway and the optional extra
//! log address (D-142, D-188), so a service that publishes one of them on
//! the host (or a native service that listens on one) can never start
//! there: Docker answers "address already in use". The agent's listeners
//! and the server's service validation both read this one list.

use std::fmt;

/// The Seq-compatible log listener (Seq, OTLP/HTTP and JSON lines).
pub const LOG_LISTENER_PORT: u16 = 5341;
/// The syslog receiver (not 514: the agent does not run as root).
pub const SYSLOG_PORT: u16 = 5514;
/// The GELF receiver (GELF's usual port).
pub const GELF_PORT: u16 = 12201;

/// The transport of a reserved port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortProtocol {
    Tcp,
    Udp,
}

impl PortProtocol {
    /// `tcp` or `udp`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }

    /// The protocol a port entry names (`tcp`, `udp`), or `None`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "tcp" => Some(Self::Tcp),
            "udp" => Some(Self::Udp),
            _ => None,
        }
    }
}

impl fmt::Display for PortProtocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The part of the agent that holds a reserved port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortOwner {
    /// [`LOG_LISTENER_PORT`].
    LogListener,
    /// [`SYSLOG_PORT`].
    SyslogReceiver,
    /// [`GELF_PORT`].
    GelfReceiver,
}

impl PortOwner {
    /// The owner as an operator reads it.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::LogListener => "the Forge agent's log listener (Seq, OTLP and JSON lines)",
            Self::SyslogReceiver => "the Forge agent's syslog receiver",
            Self::GelfReceiver => "the Forge agent's GELF receiver",
        }
    }

    /// A free host port to suggest instead.
    #[must_use]
    pub const fn alternative(self) -> u16 {
        match self {
            Self::LogListener => 5380,
            Self::SyslogReceiver => 1514,
            Self::GelfReceiver => 12202,
        }
    }
}

/// One port the agent holds on every node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReservedPort {
    pub port: u16,
    pub protocol: PortProtocol,
    pub owner: PortOwner,
}

/// Every host port the agent holds, with its protocol.
pub const AGENT_RESERVED_PORTS: [ReservedPort; 5] = [
    ReservedPort { port: LOG_LISTENER_PORT, protocol: PortProtocol::Tcp, owner: PortOwner::LogListener },
    ReservedPort { port: SYSLOG_PORT, protocol: PortProtocol::Tcp, owner: PortOwner::SyslogReceiver },
    ReservedPort { port: SYSLOG_PORT, protocol: PortProtocol::Udp, owner: PortOwner::SyslogReceiver },
    ReservedPort { port: GELF_PORT, protocol: PortProtocol::Tcp, owner: PortOwner::GelfReceiver },
    ReservedPort { port: GELF_PORT, protocol: PortProtocol::Udp, owner: PortOwner::GelfReceiver },
];

/// The reserved port `port`/`protocol`, if the agent holds it.
#[must_use]
pub fn reserved(port: u16, protocol: PortProtocol) -> Option<ReservedPort> {
    AGENT_RESERVED_PORTS.iter().copied().find(|r| r.port == port && r.protocol == protocol)
}

/// How a service would take a reserved port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortUse {
    /// A container publishes it on the host (`ports`).
    Published,
    /// A native service listens on it (`listen_port`).
    Listened,
}

/// A service that would take a port the agent holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "host port {}/{} is reserved by {} on every Forge node; {}",
    .reserved.port,
    .reserved.protocol,
    .reserved.owner.describe(),
    hint(*.used, .reserved.owner)
)]
pub struct ReservedPortError {
    pub reserved: ReservedPort,
    pub used: PortUse,
}

/// A refused spec is invalid input (400), with the message as it is.
impl From<ReservedPortError> for crate::DomainError {
    fn from(e: ReservedPortError) -> Self {
        Self::Invalid(e.to_string())
    }
}

fn hint(used: PortUse, owner: PortOwner) -> String {
    let other = owner.alternative();

    match used {
        PortUse::Published => format!("publish another host port such as {other}"),
        PortUse::Listened => format!("let the service listen on another port such as {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_listener_port_is_reserved_for_tcp_only() {
        assert_eq!(reserved(5341, PortProtocol::Tcp).map(|r| r.owner), Some(PortOwner::LogListener));
        assert_eq!(reserved(5341, PortProtocol::Udp), None);
        assert_eq!(reserved(5514, PortProtocol::Udp).map(|r| r.owner), Some(PortOwner::SyslogReceiver));
        assert_eq!(reserved(12201, PortProtocol::Tcp).map(|r| r.owner), Some(PortOwner::GelfReceiver));
        assert_eq!(reserved(8080, PortProtocol::Tcp), None);
    }

    #[test]
    fn the_error_names_the_port_the_owner_and_another_port() {
        let Some(r) = reserved(LOG_LISTENER_PORT, PortProtocol::Tcp) else { panic!("5341 is reserved") };
        let text = ReservedPortError { reserved: r, used: PortUse::Published }.to_string();

        assert_eq!(
            text,
            "host port 5341/tcp is reserved by the Forge agent's log listener (Seq, OTLP and JSON lines) on every \
             Forge node; publish another host port such as 5380"
        );
    }
}
