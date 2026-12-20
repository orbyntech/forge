//! The clap command tree: `Cli`, its global flags and the top-level commands.

use clap::{Args, Parser, Subcommand};

use crate::commands::{
    access, agents, alerts, api, api_keys, approvals, audit, auth, certificates, clusters, connectors, contexts,
    deploy, deployments, dns, docker, environments, jobs, logs, metrics, nodes, packages, plugins, projects,
    registries, service_accounts, services, sessions, settings, sites, stacks, swarm, system, tenants, tunnel, users,
    vault, webhooks,
};
use crate::out::Format;
use crate::{VERSION, history, out};

#[derive(Parser, Debug)]
#[command(name = "forge", version = VERSION, about = "Orbyn Forge CLI", propagate_version = true)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Args, Debug, Clone)]
pub struct Global {
    /// Context (connection profile) to use for this command only.
    #[arg(long, short = 'C', env = "FORGE_CONTEXT", global = true)]
    pub context: Option<String>,
    /// Server URL; with FORGE_TOKEN this targets a server without a context.
    #[arg(long, env = "FORGE_SERVER", global = true)]
    pub server: Option<String>,
    /// Bearer token (one-shot; never stored). Requires --server or a context.
    #[arg(long, env = "FORGE_TOKEN", hide_env_values = true, global = true)]
    pub token: Option<String>,
    /// Output format: table (for people), json, yaml or xml.
    #[arg(long, short = 'o', value_enum, default_value_t = Format::Table, global = true)]
    pub output: Format,
    /// Colour: auto (on a terminal, unless NO_COLOR is set), always or never.
    #[arg(long, value_enum, default_value_t = out::ColorChoice::Auto, global = true)]
    pub color: out::ColorChoice,
    /// Print long output directly instead of opening a pager.
    #[arg(long, global = true)]
    pub no_pager: bool,
    /// Never prompt; fail with a typed error where input would be needed.
    #[arg(long, global = true)]
    pub non_interactive: bool,
    /// Refuse to run unless the server's workspace id matches (production guard).
    #[arg(long, global = true)]
    pub expected_instance_id: Option<String>,
    /// Do not record this command in the local history (`forge history`).
    #[arg(long, global = true)]
    pub no_history: bool,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Manage local connection profiles (contexts).
    #[command(subcommand, alias = "context")]
    Contexts(contexts::ContextsCmd),
    /// Sign in, sign out and show the current identity.
    #[command(subcommand)]
    Auth(auth::AuthCmd),
    /// Client and server versions.
    Version,
    /// Server feature flags.
    Capabilities,
    /// Nodes (servers running the Forge agent).
    #[command(subcommand)]
    Nodes(nodes::NodesCmd),
    /// Agent versions and self-update.
    #[command(subcommand)]
    Agents(agents::AgentsCmd),
    /// Clusters.
    #[command(subcommand)]
    Clusters(clusters::ClustersCmd),
    /// Port tunnels to services, databases and SSH on nodes (like ssh -L).
    #[command(subcommand)]
    Tunnel(tunnel::TunnelCmd),
    /// A node's Docker Engine API over mutual TLS: the endpoint, the call catalog and raw calls.
    #[command(subcommand)]
    Docker(docker::DockerCmd),
    /// Container registries and their credentials (D-158).
    #[command(subcommand)]
    Registries(registries::RegistriesCmd),
    /// Deploy webhooks for CI/CD (D-159).
    #[command(subcommand)]
    Webhooks(webhooks::WebhooksCmd),
    /// Releases and rollouts of services from forge.deploy.yaml: validate, plan, apply, rollback.
    #[command(subcommand)]
    Deploy(deploy::DeployCmd),
    /// The workspace's deployments feed, newest first, and its counts over time.
    #[command(subcommand)]
    Deployments(deployments::DeploymentsCmd),
    /// Alert rules and alarms.
    #[command(subcommand)]
    Alerts(alerts::AlertsCmd),
    /// Local names (`<node>.local`) of nodes and services.
    #[command(subcommand)]
    Dns(dns::DnsCmd),
    /// Durable jobs.
    #[command(subcommand)]
    Jobs(jobs::JobsCmd),
    /// Audit log.
    #[command(subcommand)]
    Audit(audit::AuditCmd),
    /// Search service and container logs; `--follow` for new events.
    Logs(logs::LogsArgs),
    /// Fleet or cluster CPU and memory over time.
    #[command(subcommand)]
    Metrics(metrics::MetricsCmd),
    /// Plugins and publisher tooling.
    #[command(subcommand, alias = "plugin")]
    Plugins(plugins::PluginsCmd),
    /// Compose stacks: list, show, deploy, roll back, take down.
    #[command(subcommand)]
    Stacks(stacks::StacksCmd),
    /// Docker Swarm: nodes, stacks, secrets, configs, networks, volumes, services.
    #[command(subcommand)]
    Swarm(swarm::SwarmCmd),
    /// Projects: the products whose environments hold your services.
    #[command(subcommand)]
    Projects(projects::ProjectsCmd),
    /// Services: what runs in an environment, as a systemd unit or a container.
    #[command(subcommand)]
    Services(Box<services::ServicesCmd>),
    /// Changes your AI connectors asked for (MCP Ask mode): list, show, deny.
    #[command(subcommand)]
    Approvals(approvals::ApprovalsCmd),
    /// People with a Forge account.
    #[command(subcommand)]
    Users(users::UsersCmd),
    /// Role bindings: who may do what, where.
    #[command(subcommand)]
    Access(access::AccessCmd),
    /// Your personal API keys.
    #[command(subcommand, name = "api-keys")]
    ApiKeys(api_keys::ApiKeysCmd),
    /// Service accounts: non-person identities with tokens, for CI and automation.
    #[command(subcommand, name = "service-accounts")]
    ServiceAccounts(service_accounts::ServiceAccountsCmd),
    /// AI apps connected through MCP, and their OAuth clients.
    #[command(subcommand)]
    Connectors(connectors::ConnectorsCmd),
    /// Workspace settings.
    #[command(subcommand)]
    Settings(settings::SettingsCmd),
    /// Tenants.
    #[command(subcommand)]
    Tenants(tenants::TenantsCmd),
    /// Environments: where services run (in a cluster, optionally in a project).
    #[command(subcommand)]
    Environments(environments::EnvironmentsCmd),
    /// Sites: domains routed through the cluster ingress.
    #[command(subcommand)]
    Sites(sites::SitesCmd),
    /// TLS certificates.
    #[command(subcommand)]
    Certificates(certificates::CertificatesCmd),
    /// The password vault.
    #[command(subcommand)]
    Vault(vault::VaultCmd),
    /// Forge server update.
    #[command(subcommand)]
    System(system::SystemCmd),
    /// App Store packages: catalog, installations, updates.
    #[command(subcommand)]
    Packages(packages::PackagesCmd),
    /// Open terminal and exec sessions: list them, or end one.
    #[command(subcommand)]
    Sessions(sessions::SessionsCmd),
    /// This machine's record of forge commands and their output: list, follow, show, open as a page.
    History(history::HistoryArgs),
    /// Update this CLI to the latest signed release.
    Update {
        /// Only report whether a newer release exists.
        #[arg(long)]
        check: bool,
        /// Install an older release when the feed offers one.
        #[arg(long)]
        allow_downgrade: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Classify every API operation: typed command, `forge api` only, or excluded.
    Parity {
        /// Only operations that are not covered by a typed command.
        #[arg(long)]
        gaps: bool,
    },
    /// Any API operation, from the server's OpenAPI document (`forge api operations`).
    #[command(subcommand)]
    Api(api::ApiCmd),
    /// Print a shell completion script (bash, zsh, fish, powershell, elvish).
    Completion { shell: clap_complete::Shell },
    /// Describe every command and argument as JSON (for scripts and LLM agents).
    Commands,
    /// (deprecated) Same as `forge auth whoami`.
    #[command(hide = true)]
    Whoami,
    /// (deprecated) Same as `forge nodes list`.
    #[command(hide = true)]
    Servers,
    /// (deprecated) Same as `forge nodes command`.
    #[command(hide = true)]
    Command {
        // Not `server`: that id is the global `--server`.
        node: String,
        kind: String,
        #[arg(long)]
        name: Option<String>,
    },
}
