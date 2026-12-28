//! The `forge services` command line.

use clap::Subcommand;

use crate::appspec::AppFlags;
use crate::out::{self};

#[derive(Subcommand, Debug)]
pub enum ServicesCmd {
    /// The service on Docker Swarm: status, scale, restart, rollback, logs.
    #[command(subcommand)]
    Swarm(crate::commands::services::ServiceSwarmCmd),
    /// Log ingest keys: list, create, revoke and reveal.
    #[command(subcommand)]
    LogKeys(crate::commands::logs::LogKeysCmd),
    /// Show what applying a Compose-format services file would create,
    /// change, move and remove. Changes nothing.
    Plan {
        /// The services file (`-` reads stdin).
        #[arg(long, short = 'f', value_name = "FILE", default_value = "compose.yaml")]
        file: String,
        /// The environment (id or name).
        #[arg(long)]
        environment: String,
        /// Keep services this file applied before and no longer lists.
        #[arg(long)]
        no_prune: bool,
    },
    /// Apply a Compose-format services file: every entry under `services:`
    /// becomes a Forge service, placed and deployed on its nodes. Services
    /// the file applied before and no longer lists are removed.
    Apply {
        /// The services file (`-` reads stdin).
        #[arg(long, short = 'f', value_name = "FILE", default_value = "compose.yaml")]
        file: String,
        /// The environment (id or name).
        #[arg(long)]
        environment: String,
        /// Keep services this file applied before and no longer lists.
        #[arg(long)]
        no_prune: bool,
        /// Wait for the deploy and remove jobs (exit 10 if one fails, 8 on timeout).
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 1800)]
        wait_timeout_secs: u64,
        /// Apply without asking.
        #[arg(long)]
        yes: bool,
    },
    /// Change the number of nodes a service runs on (one copy per node)
    /// and deploy it on the nodes it gains.
    Scale {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// Nodes, 1 to 1000.
        replicas: u32,
        #[arg(long)]
        environment: Option<String>,
        /// Wait for the jobs (exit 10 if one fails, 8 on timeout).
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 1800)]
        wait_timeout_secs: u64,
        #[arg(long)]
        yes: bool,
    },
    /// Print a service (or with --environment and no name, every service
    /// of the environment) as a Compose-format services file.
    Export {
        #[arg(id = "service", value_name = "SERVICE")]
        app: Option<String>,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Services you can see.
    List {
        /// Only this environment (id or name).
        #[arg(long)]
        environment: Option<String>,
        /// Only services in this cluster's environments (id or name).
        #[arg(long)]
        cluster: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One service: a readable summary with its instances per node
    /// (`-o json` for the full record).
    #[command(alias = "get")]
    Show {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Print the stored value of a sealed variable. Needs `secret.read`
    /// (platform or workspace admin) and a fresh MFA; refused with an API
    /// key. Every reveal is audited.
    RevealEnv {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// The variable's name.
        key: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Create a compose stack from a container service. Every variable,
    /// sealed ones included, moves into the stack's sealed `.env` on the
    /// server (never through this terminal). Nothing is deployed and the
    /// service stays: deploy the stack, then delete the service. Sealed
    /// variables need `secret.read` (MFA; not with an API key).
    ConvertToStack {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// Stack name (default: the service's name).
        #[arg(long)]
        name: Option<String>,
        /// Node the stack is created on (default: the service's one node).
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        environment: Option<String>,
        /// Print the compose file and the variable names; create nothing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Follow the image's tag (`:latest`, `:stable`): the server asks the
    /// registry every `--every` minutes and redeploys the service when the
    /// tag points at a new digest. Without flags, shows the watch.
    Watch {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// Minutes between checks, 5 to 1440.
        #[arg(long, value_name = "MINUTES")]
        every: Option<u32>,
        /// Redeploy only inside this daily window, `HH:MM-HH:MM` in UTC.
        #[arg(long, value_name = "HH:MM-HH:MM", requires = "every")]
        window: Option<String>,
        /// Stop following the tag.
        #[arg(long, conflicts_with_all = ["every", "window"])]
        off: bool,
        #[arg(long)]
        environment: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// The service's health checks: one line per check.
    Health {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Set the service's health checks: one check with flags, or the whole
    /// policy from a file. The nodes run them at once, without a deploy.
    /// Needs `health.configure`.
    ///
    /// Example: `forge services set-health api --http 8080/healthz --for liveness`
    SetHealth(Box<crate::commands::services::SetHealthArgs>),
    /// Show or set whether endpoints stop sending requests to copies whose
    /// health checks fail. The last healthy copy always stays.
    ///
    /// Example: `forge services traffic api --unhealthy take-out`
    Traffic(crate::commands::services::TrafficArgs),
    /// Run an action on one instance: start, stop, restart, status or prepare (create the folder, user and app root before the first deploy).
    Action {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// start, stop, restart, status or prepare.
        action: String,
        /// The node (id, hostname or display name); optional when the
        /// service is placed on one node.
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        environment: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Deploy the service on its nodes. The server first installs what a
    /// node lacks: the runtimes the definition lists and, for a container,
    /// Docker Engine on a Linux node that has none (needs package.manage, MFA).
    Deploy {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        #[arg(long)]
        environment: Option<String>,
        /// Wait for the deploy jobs (exit 10 if one fails, 8 on timeout).
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 1800)]
        wait_timeout_secs: u64,
        #[arg(long)]
        yes: bool,
    },
    /// Delete a service that runs on no node.
    Delete {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        #[arg(long)]
        environment: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Create a service from flags, from a JSON definition (`--file app.json`,
    /// `@-` for stdin), or both (flags change the file's fields). Checked
    /// against the server's schema first.
    Create {
        /// The definition as JSON (`@-` reads stdin); optional with flags.
        #[arg(long)]
        file: Option<String>,
        /// The environment (id or name) the service is created in.
        #[arg(long)]
        environment: Option<String>,
        /// Name: lower-case letters, digits and dashes (at most 40).
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        flags: AppFlags,
        /// Accepted for symmetry with update and deploy: create changes
        /// nothing that runs, so it never asks.
        #[arg(long)]
        yes: bool,
    },
    /// Change a service's definition: single fields with flags, or all of it
    /// from a JSON file (same shape as create). Deploy to apply it.
    Update {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// A full definition as JSON (`@-` reads stdin). It replaces the
        /// stored one; without it the flags change the stored definition.
        #[arg(long)]
        file: Option<String>,
        /// With --file: change only the fields the file names (`env` by
        /// variable name) and keep the rest of the stored definition.
        #[arg(long, requires = "file")]
        merge: bool,
        #[command(flatten)]
        flags: AppFlags,
        /// Remove a variable (`KEY`); repeat for more.
        #[arg(long = "unset-env", value_name = "KEY")]
        unset_env: Vec<String>,
        /// Look the name up in this environment only (id or name).
        #[arg(long)]
        environment: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Set the nodes the service is placed on (repeat --node). The list
    /// replaces the placement: nodes left out are dropped if nothing was
    /// deployed there yet; take a deployed instance off with `forge services remove`.
    Place {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// A node (id, hostname or display name), optionally with its role:
        /// `<node>:active` or `<node>:standby`. Repeat for more.
        #[arg(long, required = true, value_name = "NODE[:ROLE]")]
        node: Vec<String>,
        /// The role of nodes given without one: standby instead of active.
        #[arg(long)]
        standby: bool,
        #[arg(long)]
        environment: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Adopt a running container as a service, without restarting it: Forge
    /// reads its image, environment, ports, mounts and restart policy. The
    /// first deploy replaces it with the service's own container. With
    /// `--unit`, adopt an existing systemd unit (an App Store package's, for
    /// example) as a native service: Forge starts, stops, restarts and checks
    /// it, but never deploys over it or removes it.
    ///
    /// Example: `forge services adopt --environment prod --node <node-name> rustfs`
    Adopt {
        /// The container's name or id on the node.
        #[arg(required_unless_present = "unit")]
        container: Option<String>,
        /// An existing systemd unit instead (`postgresql.service`).
        #[arg(long, conflicts_with = "container")]
        unit: Option<String>,
        /// With `--unit`: the TCP port it listens on (default health check).
        #[arg(long, requires = "unit")]
        listen_port: Option<u16>,
        /// The environment the service goes into (id or name).
        #[arg(long)]
        environment: String,
        /// The node that runs the container (id, hostname or display name).
        #[arg(long)]
        node: String,
        /// The service name (default: from the container name).
        #[arg(long)]
        name: Option<String>,
    },
    /// Show an instance's recent log lines; --follow keeps streaming
    /// (Ctrl+C stops).
    Logs {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// The node (id, hostname or display name).
        #[arg(long)]
        node: String,
        /// Lines to show (0-5000).
        #[arg(long, default_value_t = 200)]
        tail: u32,
        /// Keep printing new lines.
        #[arg(long)]
        follow: bool,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Take the service off one node (stops it and removes its unit or container).
    Remove {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// The node (id, hostname or display name); optional when the
        /// service is placed on one node.
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        environment: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Files in the service's folder on every node it is placed on (or
    /// --node): the app root is looked up per node.
    Files {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// Only these nodes (repeat); default: every node the app is placed on.
        #[arg(long)]
        node: Vec<String>,
        #[arg(long)]
        environment: Option<String>,
        #[command(subcommand)]
        op: AppFilesCmd,
    },
}

#[derive(Subcommand, Debug)]
pub enum AppFilesCmd {
    /// List a folder of the app root.
    Ls {
        #[arg(default_value = "")]
        path: String,
        /// Include hidden entries.
        #[arg(long, short = 'a')]
        all: bool,
    },
    /// Upload a local file to a path in the app root.
    Upload {
        local: std::path::PathBuf,
        remote: String,
        /// Replace an existing file.
        #[arg(long)]
        overwrite: bool,
    },
    /// Unpack an archive that is already in the app root into a new folder.
    Extract {
        archive: String,
        dest: String,
        /// Replace an existing folder atomically.
        #[arg(long)]
        replace: bool,
    },
    /// Create a folder in the app root.
    Mkdir {
        path: String,
        /// Create missing parent folders too.
        #[arg(long, short = 'p')]
        parents: bool,
    },
}
