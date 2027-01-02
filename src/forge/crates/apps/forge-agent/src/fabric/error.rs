//! The fabric feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type.
//! `From<FabricError> for AgentError` gives it the same kind it had then,
//! and `From<FabricError> for CommandError` the same refusal code, so the
//! control plane, the helper socket and the CLI see no change. No variant
//! carries key material: WireGuard keys go to `wg` on stdin, never into an
//! argument or a message.

use std::io;

use forge_catalog::fabric::Cidr;
use forge_proto::messages::RefusalCode;

use super::probe::MAX_TARGETS;
use crate::error::AgentError;
use crate::executor::CommandError;

/// A refused or failed mesh, network, names, ingress, site, DNS, firewall
/// or probe operation on this node.
#[derive(Debug, thiserror::Error)]
pub enum FabricError {
    /// The catalog refused the operation or its input; its text.
    #[error("{0}")]
    Rejected(String),
    /// A program could not be started or waited for.
    #[error("{program}: {source}")]
    Spawn { program: String, source: io::Error },
    /// A mesh command ran past its deadline.
    #[error("{cmd}: timed out")]
    CommandTimedOut { cmd: String },
    /// A firewall command ran past its deadline.
    #[error("{program} timed out")]
    FirewallTimedOut { program: String },
    /// A mesh command failed; `command` is the program and its arguments.
    #[error("{command}: {output}")]
    CommandFailed { command: String, output: String },
    /// A program failed; `output` is what it reported.
    #[error("{output}")]
    ProgramFailed { output: String },
    /// A file or folder could not be read, written or removed.
    #[error("{path}: {source}")]
    File { path: String, source: io::Error },
    /// winget could not install WireGuard for Windows.
    #[error("installing WireGuard for Windows with winget failed: {0}")]
    Winget(Box<FabricError>),
    /// No package manager installed `wireguard-tools`; `last` is the last failure.
    #[error("could not install wireguard-tools: {last} (on RHEL-like nodes it may need the EPEL repository)")]
    WireGuardInstall { last: String },
    /// The install finished, but `wg` still does not run.
    #[error("WireGuard was installed but `wg` is still not available")]
    WgStillMissing,
    /// WireGuard is not installed.
    #[error("WireGuard is not installed yet")]
    WireGuardMissing,
    /// `wg pubkey` printed something that is not a public key; the catalog's text.
    #[error("{0}")]
    BadPublicKey(String),
    /// A Windows node was chosen as a relay.
    #[error("this node was chosen as a relay, but relaying needs a Linux node")]
    RelayNeedsLinux,
    /// A container network was asked of a node that is not Linux (refusal `unsupported`).
    #[error("container networks need a Linux node")]
    NetworkNeedsLinux,
    /// Docker is older than 28.0 (refusal `unsupported`).
    #[error("docker 28.0 or newer is needed for the cluster container network (found {version})")]
    DockerTooOld { version: String },
    /// Docker is not installed (refusal `unsupported`).
    #[error("Docker is not installed on this node")]
    NoDocker,
    /// Another Docker network uses a subnet that overlaps the block.
    #[error("Docker network {other} already uses {used}, which overlaps {subnet}")]
    SubnetOverlap { other: String, used: Cidr, subnet: Cidr },
    /// The network differs, but containers still use it.
    #[error("network {name} has {count} containers on subnet {old}; redeploy stacks to move to {subnet}")]
    SubnetInUse { name: String, count: usize, old: String, subnet: Cidr },
    /// `ip -j addr` printed something that is not JSON.
    #[error("ip addr {iface}: {source}")]
    IpAddrJson { iface: String, source: serde_json::Error },
    /// The block is not inside the mesh interface's addresses.
    #[error("{subnet} is not inside the addresses of {iface}")]
    OutsideInterface { subnet: Cidr, iface: String },
    /// The forwarding switch could not be read.
    #[error("ip_forward: {0}")]
    IpForward(#[source] io::Error),
    /// The network still has containers; `containers` names them.
    #[error("network {name} still has containers attached: {containers}")]
    NetworkInUse { name: String, containers: String },
    /// A thread panicked while it held the hosts file lock.
    #[error("hosts file lock poisoned")]
    HostsLockPoisoned,
    /// A name does not end in the suffix.
    #[error("`{name}` does not end in `{tail}`")]
    NameOutsideSuffix { name: String, tail: String },
    /// A record zone is not under the suffix.
    #[error("zone {zone} is outside .{suffix}")]
    ZoneOutsideSuffix { zone: String, suffix: String },
    /// A record set holds more records than a names list may.
    #[error("too many records")]
    TooManyRecords,
    /// A record is not under the suffix.
    #[error("record {name} is outside .{suffix}")]
    RecordOutsideSuffix { name: String, suffix: String },
    /// A hosts file is a link or not a file.
    #[error("{path} is not a regular file (a link?); not touching it")]
    NotARegularFile { path: String },
    /// A hosts file is over the cap.
    #[error("{path} is {len} bytes, over the {max}-byte limit; not touching it")]
    HostsTooLarge { path: String, len: u64, max: u64 },
    /// A hosts file grew past the cap while it was read.
    #[error("{path} is over the {max}-byte limit; not touching it")]
    HostsGrew { path: String, max: u64 },
    /// A hosts file is not UTF-8.
    #[error("{path} is not UTF-8 text; not touching it")]
    HostsNotUtf8 { path: String },
    /// Another program held the hosts file on every try; `last` is the last failure.
    #[error("{last} (another program, such as antivirus, may hold the file)")]
    HostsBusy { last: String },
    /// Nginx is not installed.
    #[error("Nginx is not installed on this node (App Store → Nginx)")]
    NoNginx,
    /// Neither nginx worker group exists.
    #[error("neither the www-data nor the nginx group exists; is Nginx installed?")]
    NoNginxGroup,
    /// `nginx -t` refused the new files; the old ones are back.
    #[error("nginx -t failed; previous configuration restored:\n{0}")]
    NginxTestFailed(Box<FabricError>),
    /// keepalived is not installed.
    #[error("keepalived is not installed on this node (App Store → Keepalived)")]
    NoKeepalived,
    /// Certbot is not installed.
    #[error("TLS needs Certbot on this node (App Store → Certbot)")]
    NoCertbot,
    /// Certbot failed to issue or renew.
    #[error("certbot failed (is DNS pointing at this node?):\n{0}")]
    CertbotFailed(Box<FabricError>),
    /// The command named an uploaded certificate but did not carry it.
    #[error("the uploaded certificate was not sent with the command")]
    NoUploadedCertificate,
    /// Only Let's Encrypt certificates are renewed here.
    #[error("only Let's Encrypt certificates are renewed by Forge")]
    NotAcme,
    /// A new certificate for the site would lose names somebody else needs.
    #[error(
        "the certificate `{cert}` was made outside Forge and also covers {names}, which a new one would lose; add \
         them to the endpoint, or renew it with certbot on the node for every name"
    )]
    WouldDropNames { cert: String, names: String },
    /// Another site of the node already answers unknown names.
    #[error(
        "another site on this node already answers unknown names: its `default_server` is in {file}. Turn off \
         \"Answer unknown names\" for this endpoint, or remove `default_server` from that file"
    )]
    DefaultTaken { file: String },
    /// `nginx -t` failed after a renewal.
    #[error("nginx -t failed after renewal:\n{0}")]
    NginxTestAfterRenewal(Box<FabricError>),
    /// The site action is not one the helper knows.
    #[error("unknown site action `{action}`")]
    UnknownSiteAction { action: String },
    /// A zone name is not fully qualified.
    #[error("invalid zone `{zone}` (use example.com.)")]
    BadZone { zone: String },
    /// A name server is not fully qualified.
    #[error("name servers must be fully qualified (ns1.example.com.)")]
    BadNameServers,
    /// A record name is not inside its zone.
    #[error("`{name}` must be a fully qualified name inside {zone}")]
    NameOutsideZone { name: String, zone: String },
    /// The record type is not one Forge manages.
    #[error("record type {rtype} is not supported")]
    UnsupportedRecordType { rtype: String },
    /// The TTL or the number of values is out of range.
    #[error("ttl 30–604800 and 1–50 values")]
    BadTtlOrValues,
    /// A record value is empty, too long or spans lines.
    #[error("record values must be single lines")]
    MultilineValue,
    /// A record to delete has a bad name or type.
    #[error("invalid record")]
    BadRecord,
    /// PowerDNS is not installed.
    #[error("PowerDNS is not installed on this node (App Store → PowerDNS)")]
    NoPowerDns,
    /// The PowerDNS env file names no API URL.
    #[error("PowerDNS API URL missing")]
    NoPdnsUrl,
    /// The PowerDNS env file holds no API key (the key is never shown).
    #[error("PowerDNS API key missing")]
    NoPdnsKey,
    /// The PowerDNS API could not be reached.
    #[error("PowerDNS API ({addr}): {source}")]
    PdnsConnect { addr: String, source: io::Error },
    /// PowerDNS answered with an error status; `reason` is its message.
    #[error("PowerDNS: {reason} (HTTP {status})")]
    PdnsRefused { reason: String, status: u16 },
    /// PowerDNS did not answer in time.
    #[error("PowerDNS did not respond")]
    PdnsTimedOut,
    /// A `[v6]` target has no closing bracket.
    #[error("bad IPv6 target")]
    BadIpv6Target,
    /// A `host:port` target did not split.
    #[error("bad target")]
    BadTarget,
    /// A target's port is not a number.
    #[error("bad port in `{target}`")]
    BadPort { target: String },
    /// A target's host is empty, too long or has characters a host has not.
    #[error("invalid target `{target}`")]
    InvalidTarget { target: String },
    /// Too few or too many probe targets.
    #[error("between 1 and {MAX_TARGETS} targets")]
    TargetCount,
    /// A file operation failed; the message is the system's.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A JSON value did not encode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// An HTTP exchange with PowerDNS failed.
    #[error(transparent)]
    Http(#[from] hyper::Error),
    /// An HTTP request to PowerDNS could not be built.
    #[error(transparent)]
    HttpRequest(#[from] http::Error),
    /// A blocking task panicked or was cancelled.
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    /// An error from another part of the agent (Docker's API, private files), as it was.
    #[error(transparent)]
    Agent(#[from] AgentError),
}

impl FabricError {
    /// An I/O failure on `path`, reported as `"{path}: {source}"`.
    pub(crate) fn file(path: impl Into<String>, source: io::Error) -> Self {
        Self::File { path: path.into(), source }
    }

    /// A program that could not be started, reported as `"{program}: {source}"`.
    pub(crate) fn spawn(program: impl Into<String>, source: io::Error) -> Self {
        Self::Spawn { program: program.into(), source }
    }
}

/// A result whose error is a [`FabricError`].
pub type FabricResult<T> = Result<T, FabricError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's. The three container-network refusals reached the helper only
/// as a `CommandError`; their kind follows the refusal code.
impl From<FabricError> for AgentError {
    fn from(e: FabricError) -> Self {
        use FabricError as F;

        let text = e.to_string();

        match e {
            F::Spawn { program, source } => Self::io(program, source),
            F::File { path, source } => Self::io(path, source),
            F::PdnsConnect { addr, source } => Self::io(format!("PowerDNS API ({addr})"), source),
            F::Io(e) => Self::Io(e),
            F::Json(e) => Self::Json(e),
            F::Http(e) => Self::Http(e),
            F::HttpRequest(e) => Self::HttpRequest(e),
            F::Join(e) => Self::Join(e),
            F::Agent(e) => e,
            F::Rejected(_)
            | F::NameOutsideSuffix { .. }
            | F::ZoneOutsideSuffix { .. }
            | F::TooManyRecords
            | F::RecordOutsideSuffix { .. }
            | F::NotARegularFile { .. }
            | F::HostsTooLarge { .. }
            | F::HostsGrew { .. }
            | F::HostsNotUtf8 { .. }
            | F::NoUploadedCertificate
            | F::NotAcme
            | F::WouldDropNames { .. }
            | F::DefaultTaken { .. }
            | F::UnknownSiteAction { .. }
            | F::BadZone { .. }
            | F::BadNameServers
            | F::NameOutsideZone { .. }
            | F::UnsupportedRecordType { .. }
            | F::BadTtlOrValues
            | F::MultilineValue
            | F::BadRecord
            | F::BadIpv6Target
            | F::BadTarget
            | F::BadPort { .. }
            | F::InvalidTarget { .. }
            | F::TargetCount => Self::Invalid(text),
            F::WireGuardMissing
            | F::RelayNeedsLinux
            | F::NetworkNeedsLinux
            | F::DockerTooOld { .. }
            | F::NoDocker
            | F::NoNginx
            | F::NoNginxGroup
            | F::NoKeepalived
            | F::NoCertbot
            | F::NoPowerDns => Self::Unsupported(text),
            F::HostsBusy { .. } => Self::Busy(text),
            F::CommandTimedOut { .. }
            | F::FirewallTimedOut { .. }
            | F::CommandFailed { .. }
            | F::ProgramFailed { .. }
            | F::Winget(_)
            | F::WireGuardInstall { .. }
            | F::WgStillMissing
            | F::NginxTestFailed(_)
            | F::CertbotFailed(_)
            | F::NginxTestAfterRenewal(_)
            | F::PdnsRefused { .. }
            | F::PdnsTimedOut => Self::Tool(text),
            F::BadPublicKey(_)
            | F::SubnetOverlap { .. }
            | F::SubnetInUse { .. }
            | F::IpAddrJson { .. }
            | F::OutsideInterface { .. }
            | F::IpForward(_)
            | F::NetworkInUse { .. }
            | F::HostsLockPoisoned
            | F::NoPdnsUrl
            | F::NoPdnsKey => Self::Failed(text),
        }
    }
}

/// The helper's answer for a mesh operation: the container-network
/// refusals keep the `unsupported` code; every other condition goes without
/// one, with the variant's text.
impl From<FabricError> for CommandError {
    fn from(e: FabricError) -> Self {
        use FabricError as F;

        let code = match &e {
            F::NetworkNeedsLinux | F::DockerTooOld { .. } | F::NoDocker => Some(RefusalCode::Unsupported),
            F::Rejected(_)
            | F::Spawn { .. }
            | F::CommandTimedOut { .. }
            | F::FirewallTimedOut { .. }
            | F::CommandFailed { .. }
            | F::ProgramFailed { .. }
            | F::File { .. }
            | F::Winget(_)
            | F::WireGuardInstall { .. }
            | F::WgStillMissing
            | F::WireGuardMissing
            | F::BadPublicKey(_)
            | F::RelayNeedsLinux
            | F::SubnetOverlap { .. }
            | F::SubnetInUse { .. }
            | F::IpAddrJson { .. }
            | F::OutsideInterface { .. }
            | F::IpForward(_)
            | F::NetworkInUse { .. }
            | F::HostsLockPoisoned
            | F::NameOutsideSuffix { .. }
            | F::ZoneOutsideSuffix { .. }
            | F::TooManyRecords
            | F::RecordOutsideSuffix { .. }
            | F::NotARegularFile { .. }
            | F::HostsTooLarge { .. }
            | F::HostsGrew { .. }
            | F::HostsNotUtf8 { .. }
            | F::HostsBusy { .. }
            | F::NoNginx
            | F::NoNginxGroup
            | F::NginxTestFailed(_)
            | F::NoKeepalived
            | F::NoCertbot
            | F::CertbotFailed(_)
            | F::NoUploadedCertificate
            | F::NotAcme
            | F::WouldDropNames { .. }
            | F::DefaultTaken { .. }
            | F::NginxTestAfterRenewal(_)
            | F::UnknownSiteAction { .. }
            | F::BadZone { .. }
            | F::BadNameServers
            | F::NameOutsideZone { .. }
            | F::UnsupportedRecordType { .. }
            | F::BadTtlOrValues
            | F::MultilineValue
            | F::BadRecord
            | F::NoPowerDns
            | F::NoPdnsUrl
            | F::NoPdnsKey
            | F::PdnsConnect { .. }
            | F::PdnsRefused { .. }
            | F::PdnsTimedOut
            | F::BadIpv6Target
            | F::BadTarget
            | F::BadPort { .. }
            | F::InvalidTarget { .. }
            | F::TargetCount
            | F::Io(_)
            | F::Json(_)
            | F::Http(_)
            | F::HttpRequest(_)
            | F::Join(_)
            | F::Agent(_) => None,
        };

        Self { message: e.to_string(), code }
    }
}

#[cfg(test)]
mod tests;
