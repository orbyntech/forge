//! The `forge clusters network` subcommands and their flags.

use clap::Subcommand;

#[derive(Subcommand, Debug)]
pub enum NetworkCmd {
    /// The cluster network: its plan and what each node last reported.
    #[command(alias = "show")]
    Get {
        /// The cluster (id, name or abbreviation).
        cluster: String,
    },
    /// The next free subnet and the default domain for this cluster.
    Suggest {
        /// The cluster (id, name or abbreviation).
        cluster: String,
        /// The prefix length of the suggested subnet (16 to 24).
        #[arg(long, default_value_t = 16)]
        prefix: u8,
    },
    /// Save the cluster network plan. Flags you leave out keep the saved
    /// values; a cluster without a network gets the suggested subnet and
    /// domain. Run `apply` next.
    Set {
        /// The cluster (id, name or abbreviation).
        cluster: String,
        /// The private subnet the mesh and the container networks use (/16 to /24).
        #[arg(long, value_name = "CIDR")]
        subnet: Option<String>,
        /// The internal DNS domain, e.g. `lab.forge.internal`.
        #[arg(long)]
        domain: Option<String>,
        /// The WireGuard listen port on every node.
        #[arg(long)]
        port: Option<u16>,
        /// A node's public endpoint: `<node>=<host>:<port>` (a port forward,
        /// for example). Repeat for more; the list replaces the saved one.
        #[arg(long = "endpoint", value_name = "NODE=HOST:PORT")]
        endpoints: Vec<String>,
    },
    /// Bring every member node to the saved plan. The server then keeps
    /// them there.
    Apply {
        /// The cluster (id, name or abbreviation).
        cluster: String,
        /// Wait until every node reports `ok` or `failed`.
        #[arg(long)]
        wait: bool,
        /// How long `--wait` waits.
        #[arg(long, default_value_t = 300)]
        wait_timeout_secs: u64,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Retry one node now, without waiting for its back-off.
    Resync {
        /// The cluster (id, name or abbreviation).
        cluster: String,
        /// The node (id, hostname or display name).
        node: String,
    },
    /// Remove the cluster network: its plan, and on every online member its
    /// container network and mesh interface.
    Remove {
        /// The cluster (id, name or abbreviation).
        cluster: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}
