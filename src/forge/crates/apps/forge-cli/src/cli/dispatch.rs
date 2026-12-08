//! Runs the parsed command and lists the command tree.

use clap::CommandFactory;

use super::{Cli, Cmd};
use crate::error::Result;
use crate::out::Format;
use crate::{
    admincmd, agentscmd, alertscmd, apicmd, cmds, containercmd, deploycmd, dockercmd, history, logscmd, out, parity,
    profilescmd, projectcmd, rescmd, swarmcmd, termcmd, tunnelcmd, updatecmd,
};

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
        Cmd::Contexts(c) => cmds::contexts(g, c).await,
        Cmd::Auth(c) => cmds::auth(g, c).await,
        Cmd::Version => cmds::version(g).await,
        Cmd::Capabilities => cmds::simple_get(g, "/api/capabilities").await,
        Cmd::Nodes(c) => cmds::nodes(g, c).await,
        Cmd::Clusters(c) => cmds::clusters(g, c).await,
        Cmd::Dns(c) => cmds::dns(g, c).await,
        Cmd::Alerts(c) => alertscmd::run(g, c).await,
        Cmd::Tunnel(c) => tunnelcmd::run(g, c).await,
        Cmd::Docker(c) => dockercmd::run(g, c).await,
        Cmd::Registries(c) => containercmd::registries(g, c).await,
        Cmd::Webhooks(c) => containercmd::webhooks(g, c).await,
        Cmd::Deploy(c) => deploycmd::run(g, c).await,
        Cmd::Agents(c) => agentscmd::run(g, c).await,
        Cmd::Jobs(c) => cmds::jobs(g, c).await,
        Cmd::Audit(c) => cmds::audit(g, c).await,
        Cmd::Logs(a) => logscmd::run(g, a).await,
        Cmd::Plugins(c) => cmds::plugins(g, c).await,
        Cmd::Stacks(c) => rescmd::stacks(g, c).await,
        Cmd::Swarm(c) => swarmcmd::run(g, c).await,
        Cmd::Projects(c) => projectcmd::run(g, c).await,
        Cmd::Services(c) => rescmd::services(g, *c).await,
        Cmd::Approvals(c) => admincmd::approvals(g, c).await,
        Cmd::Users(c) => admincmd::users(g, c).await,
        Cmd::Access(c) => admincmd::access(g, c).await,
        Cmd::ApiKeys(c) => admincmd::api_keys(g, c).await,
        Cmd::ServiceAccounts(c) => profilescmd::service_accounts(g, c).await,
        Cmd::Connectors(c) => admincmd::connectors(g, c).await,
        Cmd::Settings(c) => admincmd::settings(g, c).await,
        Cmd::Tenants(c) => admincmd::tenants(g, c).await,
        Cmd::Environments(c) => admincmd::environments(g, c).await,
        Cmd::Sites(c) => admincmd::sites(g, c).await,
        Cmd::Certificates(c) => admincmd::certificates(g, c).await,
        Cmd::Vault(c) => admincmd::vault(g, c).await,
        Cmd::System(c) => admincmd::system(g, c).await,
        Cmd::Packages(c) => admincmd::packages(g, c).await,
        Cmd::Sessions(c) => termcmd::sessions(g, c).await,
        Cmd::History(a) => history::run(g, a).await,
        Cmd::Update { check, allow_downgrade, yes } => updatecmd::run(g, check, yes, allow_downgrade).await,
        Cmd::Parity { gaps } => parity::run(g, gaps).await,
        Cmd::Api(c) => apicmd::run(g, c).await,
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
        Cmd::Whoami => cmds::auth(g, cmds::AuthCmd::Whoami).await,
        Cmd::Servers => {
            cmds::nodes(
                g,
                cmds::NodesCmd::List {
                    cluster: None,
                    workspace: None,
                    paging: out::Paging { p: out::PageArgs { limit: 0, page: 1 }, all: true },
                },
            )
            .await
        }
        Cmd::Command { server, kind, name } => {
            cmds::nodes(g, cmds::NodesCmd::Command { node: server, kind, name, no_wait: false, timeout_secs: 25 }).await
        }
    }
}
