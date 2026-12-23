//! The `forge stacks` command line.

use clap::Subcommand;

use crate::out::{self, Col};

pub(crate) const STACK_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("KIND", "/kind"),
    ("REVISION", "/revision"),
    ("DEPLOYED", "/deployed_revision"),
    ("NODES", "/node_count"),
    ("STATUS", "/node_status"),
];

#[derive(Subcommand, Debug)]
pub enum StacksCmd {
    #[command(flatten)]
    Templates(crate::commands::stacks::TemplatesCmd),
    /// Compose stacks you can see.
    List {
        /// Only this environment (id or name).
        #[arg(long)]
        environment: Option<String>,
        /// Only stacks with services on this node (id, hostname or display name).
        #[arg(long)]
        node: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One stack: its compose file, policy preview and service state per node.
    #[command(alias = "get")]
    Show {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Saved revisions of a stack.
    Revisions {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Deploy the latest (or a given) revision on its nodes.
    Deploy {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
        /// Revision to deploy; default: the latest.
        #[arg(long)]
        revision: Option<i64>,
        /// Services to start (comma-separated; their dependencies too); default: all.
        #[arg(long, value_delimiter = ',')]
        services: Vec<String>,
        /// Pull images again even when present.
        #[arg(long)]
        pull: bool,
        /// Wait for the deploy jobs (exit 10 if one fails, 8 on timeout).
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 1800)]
        wait_timeout_secs: u64,
        #[arg(long)]
        yes: bool,
    },
    /// Follow the tags of the stack's images: the server asks their
    /// registries every `--every` minutes and deploys the stack again (with
    /// pull) when a tag points at a new digest. Images written
    /// `repo:${FORGE_TAG}` follow the tag the stack's .env holds. Without
    /// flags, shows the watch.
    Watch {
        stack: String,
        /// Minutes between checks, 5 to 1440.
        #[arg(long, value_name = "MINUTES")]
        every: Option<u32>,
        /// Redeploy only inside this daily window, `HH:MM-HH:MM` in UTC.
        #[arg(long, value_name = "HH:MM-HH:MM", requires = "every")]
        window: Option<String>,
        /// Stop following the tags.
        #[arg(long, conflicts_with_all = ["every", "window"])]
        off: bool,
        #[arg(long)]
        environment: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Deploy an older revision (default: the one before the deployed one).
    Rollback {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
        /// Revision to go back to.
        #[arg(long)]
        to: Option<i64>,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 1800)]
        wait_timeout_secs: u64,
        #[arg(long)]
        yes: bool,
    },
    /// Stop and remove the stack's containers (files in a folder you chose stay).
    Down {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
        /// Only on this node.
        #[arg(long)]
        node: Option<String>,
        /// Also remove the stack's named volumes: their data is lost.
        #[arg(long)]
        volumes: bool,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 1800)]
        wait_timeout_secs: u64,
        #[arg(long)]
        yes: bool,
    },
    /// Start, stop, restart or pull services on one node.
    Service {
        stack: String,
        /// start, stop, restart or pull.
        action: String,
        /// The node (id, hostname or display name).
        #[arg(long)]
        node: String,
        /// Services (comma-separated); default: all on that node.
        #[arg(long, value_delimiter = ',')]
        services: Vec<String>,
        #[arg(long)]
        environment: Option<String>,
        #[arg(long)]
        wait: bool,
    },
    /// The last log lines of one service on one node.
    Logs {
        stack: String,
        service: String,
        #[arg(long)]
        node: String,
        #[arg(long, default_value_t = 200)]
        tail: u32,
        #[arg(long)]
        environment: Option<String>,
    },
    #[command(flatten)]
    Edit(StackEditCmd),
    #[command(flatten)]
    Doc(crate::commands::stacks::StackDocCmd),
}

/// Creating and editing stacks from compose files (for CI pipelines).
#[derive(Subcommand, Debug)]
pub enum StackEditCmd {
    /// Create a stack from a compose file (`--dry-run` shows the plan only).
    Create {
        /// Stack name (a-z, 0-9, `-`, `_`).
        name: String,
        /// Environment (id or name).
        #[arg(long)]
        environment: String,
        /// Node the stack is created on (services without placement run here).
        #[arg(long)]
        node: String,
        /// Compose file (`-` for stdin).
        #[arg(long, short = 'f')]
        compose: String,
        /// `.env` file for the stack.
        #[arg(long)]
        env_file: Option<std::path::PathBuf>,
        /// Folder on the node (default: Forge's stack folder).
        #[arg(long)]
        dir: Option<String>,
        /// Revision note.
        #[arg(long)]
        note: Option<String>,
        /// Validate and show the placement and policy plan; save nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Save a new revision from a compose file and/or `.env` file (deploy it with `deploy`).
    Update {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
        /// New compose file (`-` for stdin).
        #[arg(long, short = 'f')]
        compose: Option<String>,
        /// New `.env` file; omitted keeps the stored variables.
        #[arg(long)]
        env_file: Option<std::path::PathBuf>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Delete a stack that is down on every node.
    Delete {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Read the service state from every node again.
    Refresh {
        stack: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// The compose file of one saved revision.
    Revision {
        stack: String,
        revision: i64,
        #[arg(long)]
        environment: Option<String>,
    },
}
