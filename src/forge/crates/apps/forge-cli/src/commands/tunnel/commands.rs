//! The `forge tunnel` subcommands and the target flags.

use std::net::IpAddr;

use clap::{Args, Subcommand};

/// What a tunnel or a grant points at. `--service` is the generic selector;
/// `--app`, `--stack` and `--db` narrow it to one kind.
#[derive(Args, Debug, Clone, Default)]
pub struct TargetArgs {
    /// A service: its service port on the nodes it runs on.
    #[arg(long, value_name = "NAME", conflicts_with_all = ["stack", "service", "db", "ssh"])]
    pub app: Option<String>,
    /// A compose stack; name the service in it with --service.
    #[arg(long, value_name = "NAME", requires = "service", conflicts_with_all = ["db", "ssh"])]
    pub stack: Option<String>,
    /// A service by name, of any kind (service, stack service or
    /// package); with --stack, the service in that stack.
    #[arg(long, value_name = "NAME", conflicts_with_all = ["db", "ssh"])]
    pub service: Option<String>,
    /// A database: an App Store package installation.
    #[arg(long, value_name = "NAME", conflicts_with = "ssh")]
    pub db: Option<String>,
    /// The node (id, hostname or name). Required for --ssh and for a raw
    /// --port; for a service it picks one of the nodes the service runs on.
    #[arg(long, short = 'n', value_name = "NODE")]
    pub node: Option<String>,
    /// The node's SSH port (needs --node).
    #[arg(long, requires = "node")]
    pub ssh: bool,
    /// One port of a service that listens on several; with --node alone, a
    /// raw port on the node (administrators, `network.tunnel.any`).
    #[arg(long, short = 'p', value_name = "PORT")]
    pub port: Option<u16>,
    /// The service's environment, when the name exists in more than one.
    #[arg(long, value_name = "ENVIRONMENT")]
    pub environment: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum TunnelCmd {
    /// Forward a local port to a service, a database or SSH on a node (runs until Ctrl-C).
    Open {
        #[command(flatten)]
        target: TargetArgs,
        /// Every port of a service that listens on several (one tunnel each).
        #[arg(long, conflicts_with = "port")]
        all: bool,
        /// The local port to listen on; default: the remembered port for
        /// this target, else a free one (which is then remembered).
        #[arg(long, short = 'l', value_name = "LOCAL_PORT")]
        local_port: Option<u16>,
        /// The local address to listen on.
        #[arg(long, default_value = "127.0.0.1")]
        bind: IpAddr,
        /// Allow --bind on an address other machines can reach. Anyone who
        /// can reach it can use the tunnel.
        #[arg(long)]
        allow_remote_bind: bool,
        /// How long the tunnel may stay open: 30m, 8h, 3d or never
        /// (`never` needs `[tunnels] allow_never_expiry` and an admin role).
        #[arg(long = "for", value_name = "DURATION", default_value = "8h")]
        lifetime: String,
        /// Connect straight to the node's SSH port instead of relaying
        /// through the Forge server. Needs the node's SSH endpoint
        /// reachable from here.
        #[arg(long)]
        direct: bool,
        /// Why you need the tunnel, for the audit log. Required for a raw
        /// port; asked for when omitted on a terminal.
        #[arg(long, value_name = "TEXT")]
        reason: Option<String>,
    },
    /// List your open tunnels.
    List {
        /// Everyone's tunnels (needs user.manage).
        #[arg(long)]
        all: bool,
    },
    /// Close a tunnel and its connections.
    Close {
        /// The tunnel id (from `forge tunnel list`).
        #[arg(value_name = "ID", required_unless_present = "id_flag")]
        id: Option<String>,
        /// Same as the positional id (kept for scripts).
        #[arg(long = "id", hide = true)]
        id_flag: Option<String>,
    },
    /// The local ports this machine remembers for tunnel targets.
    Ports {
        #[command(subcommand)]
        action: Option<PortsCmd>,
    },
    /// Explicit tunnel grants for people without a role on the service (administrators).
    #[command(subcommand)]
    Grants(GrantsCmd),
}

#[derive(Subcommand, Debug)]
pub enum PortsCmd {
    /// Forget the remembered local port of a target (`app:site@lab-b:8080`,
    /// or the target name such as `site`).
    Forget {
        /// The mapping key as `forge tunnel ports` shows it, or a target name.
        target: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum GrantsCmd {
    /// List tunnel grants.
    List {
        /// Expired and revoked grants too.
        #[arg(long)]
        all: bool,
    },
    /// Grant one person access to a service, a database, SSH or a raw port.
    Create {
        /// The person (username, email or user id).
        #[arg(long, value_name = "USER")]
        user: String,
        #[command(flatten)]
        target: TargetArgs,
        /// How long the grant lasts: 30m, 8h, 3d or never (`never` needs
        /// `[tunnels] allow_never_expiry`).
        #[arg(long = "for", value_name = "DURATION", default_value = "8h")]
        lifetime: String,
        /// Why the grant exists (shown in the list and the audit log).
        #[arg(long)]
        note: Option<String>,
    },
    /// Revoke a grant; its live tunnels close.
    Revoke {
        /// The grant id (from `forge tunnel grants list`).
        #[arg(value_name = "ID")]
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}
