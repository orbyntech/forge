//! Runs the parsed command and lists the command tree.

use clap::CommandFactory;

use super::{Cli, Cmd};
use crate::commands::{
    access, agents, alerts, api, api_keys, approvals, audit, auth, certificates, clusters, connectors, contexts,
    deploy, deployments, dns, docker, environments, jobs, logs, metrics, nodes, packages, plugins, projects,
    registries, service_accounts, services, sessions, settings, sites, stacks, swarm, system, tenants, tunnel, update,
    users, vault, version, webhooks,
};
use crate::error::Result;
use crate::out::Format;
use crate::{history, out, parity};

pub(super) fn command_tree(c: &clap::Command) -> serde_json::Value {
    let args: Vec<serde_json::Value> = c
        .get_arguments()
        .filter(|a| !a.is_hide_set() && a.get_id() != "help" && a.get_id() != "version")
        .map(|a| {
            serde_json::json!({
                "name": a.get_id().as_str(),
                "long": a.get_long(),
                "short": a.get_short().map(|s| s.to_string()),
                "positional": a.is_positional(),
                "required": a.is_required_set(),
                "global": a.is_global_set(),
                "help": a.get_help().map(ToString::to_string),
                "values": a.get_possible_values().iter().map(|v| v.get_name().to_owned()).collect::<Vec<_>>(),
            })
        })
        .collect();
    let subs: Vec<serde_json::Value> = c.get_subcommands().filter(|s| !s.is_hide_set()).map(command_tree).collect();

    serde_json::json!({
        "name": c.get_name(),
        "about": c.get_about().map(ToString::to_string),
        "arguments": args,
        "subcommands": subs,
    })
}

pub(crate) async fn run(cli: Cli) -> Result<()> {
    let g = &cli.global;

    match cli.cmd {
        Cmd::Contexts(c) => contexts::contexts(g, c).await,
        Cmd::Auth(c) => auth::auth(g, c).await,
        Cmd::Version => version::version(g).await,
        Cmd::Capabilities => version::simple_get(g, "/api/capabilities").await,
        Cmd::Nodes(c) => nodes::nodes(g, c).await,
        Cmd::Clusters(c) => clusters::clusters(g, c).await,
        Cmd::Dns(c) => dns::dns(g, c).await,
        Cmd::Alerts(c) => alerts::run(g, c).await,
        Cmd::Tunnel(c) => tunnel::run(g, c).await,
        Cmd::Docker(c) => docker::run(g, c).await,
        Cmd::Registries(c) => registries::registries(g, c).await,
        Cmd::Webhooks(c) => webhooks::webhooks(g, c).await,
        Cmd::Deploy(c) => deploy::run(g, c).await,
        Cmd::Deployments(c) => deployments::run(g, c).await,
        Cmd::Agents(c) => agents::run(g, c).await,
        Cmd::Jobs(c) => jobs::jobs(g, c).await,
        Cmd::Audit(c) => audit::audit(g, c).await,
        Cmd::Logs(a) => logs::run(g, a).await,
        Cmd::Metrics(c) => metrics::run(g, c).await,
        Cmd::Plugins(c) => plugins::plugins(g, c).await,
        Cmd::Stacks(c) => stacks::stacks(g, c).await,
        Cmd::Swarm(c) => swarm::run(g, c).await,
        Cmd::Projects(c) => projects::run(g, c).await,
        Cmd::Services(c) => services::services(g, *c).await,
        Cmd::Approvals(c) => approvals::approvals(g, c).await,
        Cmd::Users(c) => users::users(g, c).await,
        Cmd::Access(c) => access::access(g, c).await,
        Cmd::ApiKeys(c) => api_keys::api_keys(g, c).await,
        Cmd::ServiceAccounts(c) => service_accounts::service_accounts(g, c).await,
        Cmd::Connectors(c) => connectors::connectors(g, c).await,
        Cmd::Settings(c) => settings::settings(g, c).await,
        Cmd::Tenants(c) => tenants::tenants(g, c).await,
        Cmd::Environments(c) => environments::environments(g, c).await,
        Cmd::Sites(c) => sites::sites(g, c).await,
        Cmd::Certificates(c) => certificates::certificates(g, c).await,
        Cmd::Vault(c) => vault::vault(g, c).await,
        Cmd::System(c) => system::system(g, c).await,
        Cmd::Packages(c) => packages::packages(g, c).await,
        Cmd::Sessions(c) => sessions::sessions(g, c).await,
        Cmd::History(a) => history::run(g, a).await,
        Cmd::Update { check, allow_downgrade, yes } => update::run(g, check, yes, allow_downgrade).await,
        Cmd::Parity { gaps } => parity::run(g, gaps).await,
        Cmd::Api(c) => api::run(g, c).await,
        Cmd::Completion { shell } => {
            let mut buf = Vec::new();
            clap_complete::generate(shell, &mut Cli::command(), "forge", &mut buf);

            // A closed pipe (`| head`) is not an error.
            history::capture::tee(&buf);
            let _ = std::io::Write::write_all(&mut std::io::stdout().lock(), &buf);
            Ok(())
        }
        Cmd::Commands => {
            out::result(Format::Json, &command_tree(&Cli::command()), None);
            Ok(())
        }
        Cmd::Whoami => auth::auth(g, auth::AuthCmd::Whoami).await,
        Cmd::Servers => {
            nodes::nodes(
                g,
                nodes::NodesCmd::List {
                    cluster: None,
                    workspace: None,
                    paging: out::Paging { p: out::PageArgs { limit: 0, page: 1 }, all: true },
                },
            )
            .await
        }
        Cmd::Command { server, kind, name } => {
            nodes::nodes(g, nodes::NodesCmd::Command { node: server, kind, name, no_wait: false, timeout_secs: 25 })
                .await
        }
    }
}
