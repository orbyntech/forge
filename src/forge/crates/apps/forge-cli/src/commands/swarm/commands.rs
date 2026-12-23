//! The `forge swarm` subcommands and their arguments.

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;

use crate::commands::clusters::Role;
use crate::commands::services::ServiceSwarmCmd;
use crate::support::container::WaitFlags;

#[derive(Subcommand, Debug)]
pub enum SwarmCmd {
    /// Members, live nodes and manager quorum.
    Status { cluster: String },
    /// Create the swarm: the node becomes its first manager.
    Init {
        cluster: String,
        node: String,
        /// Address other nodes reach this one on (default: the mesh address
        /// when the node has one; see `forge swarm addresses`).
        #[arg(long)]
        advertise_addr: Option<String>,
        /// Overlay address pool (CIDR); repeat for more.
        #[arg(long = "addr-pool", value_name = "CIDR")]
        addr_pools: Vec<String>,
        #[arg(long)]
        autolock: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Add a node to the swarm.
    Join {
        cluster: String,
        node: String,
        #[arg(long, value_enum, default_value = "worker")]
        role: Role,
        #[arg(long)]
        advertise_addr: Option<String>,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Remove a node from the swarm.
    Leave {
        cluster: String,
        node: String,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// The swarm's nodes as a manager sees them.
    Nodes { cluster: String },
    /// Make a worker a manager.
    Promote { cluster: String, node: String },
    /// Make a manager a worker.
    Demote { cluster: String, node: String },
    /// Move the node's tasks away and schedule nothing new on it.
    Drain { cluster: String, node: String },
    /// Schedule tasks on the node again.
    Activate { cluster: String, node: String },
    /// Keep the node's tasks, schedule nothing new on it.
    Pause { cluster: String, node: String },
    /// Replace a node's labels (placement rules use them).
    Labels {
        cluster: String,
        node: String,
        /// `KEY=VALUE`; repeat.
        #[arg(long = "label", value_name = "KEY=VALUE")]
        labels: Vec<String>,
        /// Remove every label.
        #[arg(long, conflicts_with = "labels")]
        clear: bool,
    },
    /// Rotate the join tokens.
    Tokens {
        cluster: String,
        #[arg(long)]
        worker: bool,
        #[arg(long)]
        manager: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Addresses a node could advertise, the mesh address first.
    Addresses { cluster: String, node: String },
    /// Switch a cluster between Default and Swarm mode (checked first).
    Convert {
        cluster: String,
        #[arg(long, value_enum)]
        to: Mode,
        /// Only run the checks.
        #[arg(long)]
        check: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Compose stacks deployed to the swarm.
    #[command(subcommand)]
    Stacks(StackCmd),
    /// Swarm secrets (values never leave Forge's request).
    #[command(subcommand)]
    Secrets(ObjectCmd),
    /// Swarm configs.
    #[command(subcommand)]
    Configs(ObjectCmd),
    /// Overlay networks, the routing mesh and the shared network.
    #[command(subcommand)]
    Networks(NetworkCmd),
    /// Docker volumes on every node of the swarm.
    Volumes { cluster: String },
    /// CPU and memory of a stack's running tasks, sampled now.
    Stats {
        #[command(flatten)]
        stack: StackRef,
    },
    /// A Forge service running as a Swarm service.
    #[command(subcommand)]
    Services(ServiceSwarmCmd),
}

#[derive(ValueEnum, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Default,
    Swarm,
}

#[derive(Args, Debug, Clone)]
pub struct StackRef {
    /// Stack id or name.
    pub stack: String,
    /// The stack's environment, when the name is ambiguous.
    #[arg(long)]
    pub environment: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum StackCmd {
    /// Stacks in the cluster's environments, and the revision deployed.
    Ls { cluster: String },
    /// Services, replicas, ports and recent tasks of a stack.
    Ps {
        #[command(flatten)]
        stack: StackRef,
        /// Every task, not only the newest per service.
        #[arg(long)]
        all: bool,
    },
    /// Deploy a revision (default: the latest; an older one rolls back).
    Deploy {
        #[command(flatten)]
        stack: StackRef,
        #[arg(long)]
        revision: Option<i64>,
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Remove the stack from the swarm (volumes stay).
    Rm {
        #[command(flatten)]
        stack: StackRef,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Line differences between two revisions (default: deployed → latest).
    Diff {
        #[command(flatten)]
        stack: StackRef,
        #[arg(long)]
        from: Option<i64>,
        #[arg(long)]
        to: Option<i64>,
    },
    /// Set a stack service's replica count.
    Scale {
        #[command(flatten)]
        stack: StackRef,
        service: String,
        replicas: u32,
    },
    /// Replace every task of a stack service.
    Restart {
        #[command(flatten)]
        stack: StackRef,
        service: String,
    },
    /// Return a stack service to its previous spec.
    Rollback {
        #[command(flatten)]
        stack: StackRef,
        service: String,
        #[arg(long)]
        yes: bool,
    },
    /// The last lines of a stack service's logs.
    Logs {
        #[command(flatten)]
        stack: StackRef,
        service: String,
        #[arg(long, default_value_t = 200)]
        tail: u32,
    },
}

#[derive(Subcommand, Debug)]
pub enum ObjectCmd {
    /// Every version, the services using it.
    Ls { cluster: String },
    /// Create the first version.
    Create {
        cluster: String,
        name: String,
        /// File with the value (`-`: standard input). Never pass a secret as an argument.
        #[arg(long, value_name = "PATH", conflicts_with = "from_vault")]
        value_file: Option<String>,
        /// A credential vault item id (administrators).
        #[arg(long, value_name = "ITEM")]
        from_vault: Option<String>,
    },
    /// Create the next version; redeploy the stacks that use it.
    Rotate {
        cluster: String,
        name: String,
        #[arg(long, value_name = "PATH", conflicts_with = "from_vault")]
        value_file: Option<String>,
        #[arg(long, value_name = "ITEM")]
        from_vault: Option<String>,
    },
    /// Remove one version (`<name>.v<N>`) no service uses.
    Rm {
        cluster: String,
        docker_name: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Remove old versions no service uses.
    Prune {
        cluster: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum NetworkCmd {
    /// Swarm networks: subnets, encryption, attached services.
    Ls { cluster: String },
    /// Create the shared network `forge-shared` if it is missing.
    Shared { cluster: String },
}
