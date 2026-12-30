//! The agent directory and the dispatch of one admitted request.

use forge_agent::error::AgentError;
use forge_agent::helper::{HelperRequest, HelperResponse};
use forge_agent::service;
use forge_core::{Clock, SystemClock};

use super::{app_request, capabilities, container_request, data, follow_request, ok_data, package_request};

/// The agent state directory (`serve --agent-dir`).
pub(super) fn agent_dir() -> std::path::PathBuf {
    AGENT_DIR.get().cloned().unwrap_or_else(|| std::path::PathBuf::from("/var/lib/forge-agent"))
}

pub(super) static AGENT_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// What a request handler shares with the others of this helper run.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) health: std::sync::Arc<forge_agent::health::exec::Runner>,
    /// Container logs and samples (`serve` only).
    #[cfg(unix)]
    pub(crate) containers: Option<forge_agent::telemetry::container_telemetry::Collector>,
    /// Recent Docker events; filled by `serve` only.
    #[cfg(unix)]
    pub(crate) docker_events: forge_agent::apps::docker_ops::EventLog,
    /// Commands of terminals Forge opened; filled by `serve` only.
    pub(crate) commands: forge_agent::command_log::CommandLog,
}

pub(crate) async fn handle(
    req: HelperRequest,
    progress: Option<tokio::sync::mpsc::UnboundedSender<String>>,
    ctx: Ctx,
) -> HelperResponse {
    let health = ctx.health.clone();
    let manager = service::platform();

    match req {
        HelperRequest::RestartService { name } => match manager.restart(&name).await {
            Ok(()) => HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: None },
            Err(e) => HelperResponse::failed(e),
        },
        HelperRequest::ServiceStatus { name } => match manager.status(&name).await {
            Ok(s) => HelperResponse {
                ok: true,
                state: serde_json::to_value(s).ok().and_then(|v| v.as_str().map(str::to_owned)),
                error: None,
                output: None,
                details: None,
                data: None,
            },
            Err(e) => HelperResponse::failed(e),
        },
        HelperRequest::Container { container } => container_request(&container).await,
        #[cfg(unix)]
        HelperRequest::ContainerState { name } => data(forge_agent::docker::container_state(&name).await),
        #[cfg(not(unix))]
        HelperRequest::ContainerState { .. } => HelperResponse::failed("containers are not supported on this OS yet"),
        HelperRequest::App { action, spec, cursor, .. } if action == "follow" => {
            follow_request(&spec, &cursor, progress.as_ref()).await
        }
        HelperRequest::App { action, spec, tail, registry_auth, .. } => {
            let r = app_request(&action, &spec, tail, registry_auth.as_ref()).await;

            // The command checks the helper may run follow what is deployed (D-111).
            if r.ok {
                let (dir, now_ms) = (forge_agent::health::exec::state_dir(), SystemClock.now().0);

                // Best effort and logged inside: it never fails the app action.
                let _ = tokio::task::spawn_blocking(move || {
                    forge_agent::health::exec::on_app_action(&dir, &action, &spec, now_ms);
                })
                .await;
            }

            r
        }
        HelperRequest::HealthPolicy { health: policy, issued_at_ms } => {
            let at = forge_agent::health::exec::Times { issued_at_ms, now_ms: SystemClock.now().0 };
            let stored = tokio::task::spawn_blocking(move || {
                forge_agent::health::exec::store(&forge_agent::health::exec::state_dir(), &policy, at)
            })
            .await;

            match stored {
                Ok(Ok(applied)) => data(serde_json::to_value(applied).map_err(AgentError::from)),
                Ok(Err(e)) => HelperResponse::failed(e.to_string()),
                Err(e) => HelperResponse::failed(e.to_string()),
            }
        }
        HelperRequest::HealthCheck { check } => {
            data(serde_json::to_value(health.run(&check).await).map_err(AgentError::from))
        }
        HelperRequest::Site { action, spec } => data(forge_agent::fabric::sites::site_action(&action, &spec).await),
        HelperRequest::Dns { dns } => data(forge_agent::fabric::sites::dns_action(&dns).await),
        HelperRequest::Ingress { ingress } => data(forge_agent::fabric::ingress::run_op(&ingress).await),
        // A refusal code travels in `data` (`executor::refusal_code`).
        HelperRequest::Fabric { fabric } => match forge_agent::fabric::mesh::run_op(&fabric).await {
            Ok(v) => ok_data(v),
            Err(e) => e.into_response(),
        },
        HelperRequest::Names { suffix, entries, containers, records } => {
            let r = forge_agent::fabric::host_names::apply(suffix, entries, containers).await;

            match (r, records) {
                (Ok(mut v), Some(rec)) => match forge_agent::fabric::host_names::write_records(&rec).await {
                    Ok(()) => {
                        #[cfg(unix)]
                        forge_agent::fabric::mesh::dns::on_records_written().await;

                        v["records"] = serde_json::json!(rec.records.len());
                        ok_data(v)
                    }
                    Err(e) => HelperResponse::failed(e),
                },
                (r, _) => data(r),
            }
        }
        HelperRequest::Files { files } => data(forge_agent::files::run_async(files).await),
        HelperRequest::UpdateAgent { update } => {
            let dir = agent_dir();
            match tokio::task::spawn_blocking(move || forge_agent::updates::self_update::apply(&update, &dir)).await {
                Ok(Ok(v)) => ok_data(v),
                // A refusal code travels in `data` (`executor::refusal_code`).
                Ok(Err(e)) => e.into_response(),
                Err(e) => HelperResponse::failed(e.to_string()),
            }
        }
        HelperRequest::ConfirmUpdate {} => data(forge_agent::updates::self_update::confirm(&agent_dir())),
        #[cfg(unix)]
        HelperRequest::Stack { stack } => data(forge_agent::stacks::compose::run_op(&stack).await),
        #[cfg(not(unix))]
        HelperRequest::Stack { .. } => HelperResponse::failed("compose stacks need a Linux node"),
        #[cfg(unix)]
        HelperRequest::DockerTls { docker_tls } => data(forge_agent::docker_tls::run(&docker_tls).await),
        #[cfg(not(unix))]
        HelperRequest::DockerTls { .. } => HelperResponse::failed("the Docker TLS endpoint needs a Linux node"),
        #[cfg(unix)]
        HelperRequest::Docker { docker } => data(forge_agent::apps::docker_ops::run(&docker, &ctx.docker_events).await),
        #[cfg(not(unix))]
        HelperRequest::Docker { .. } => HelperResponse::failed("Docker resources need a Linux node"),
        #[cfg(unix)]
        HelperRequest::Swarm { swarm } => data(forge_agent::stacks::swarm::run(&swarm).await),
        #[cfg(not(unix))]
        HelperRequest::Swarm { .. } => HelperResponse::failed("Docker Swarm needs a Linux node"),
        #[cfg(unix)]
        HelperRequest::LoginAccounts {} => ok_data(serde_json::json!(forge_agent::terminal_accounts::gather().await)),
        #[cfg(unix)]
        HelperRequest::PrivilegedAccounts {} => data(
            forge_agent::privileged_accounts::gather()
                .await
                .and_then(|p| serde_json::to_value(p).map_err(|e| AgentError::failed(e.to_string()))),
        ),
        #[cfg(unix)]
        HelperRequest::DirectLogins {} => data(
            forge_agent::direct_logins::gather()
                .await
                .and_then(|p| serde_json::to_value(p).map_err(|e| AgentError::failed(e.to_string()))),
        ),
        #[cfg(unix)]
        HelperRequest::TerminalAccount { name, sudo } => {
            data(forge_agent::terminal_accounts::ensure(&name, sudo).await)
        }
        #[cfg(not(unix))]
        HelperRequest::LoginAccounts {}
        | HelperRequest::PrivilegedAccounts {}
        | HelperRequest::DirectLogins {}
        | HelperRequest::TerminalAccount { .. } => HelperResponse::failed("terminal accounts need a Linux node"),
        HelperRequest::Process { process } => data(
            tokio::task::spawn_blocking(move || forge_agent::telemetry::processes::run(&process))
                .await
                .unwrap_or_else(|e| Err(e.into())),
        ),
        HelperRequest::Package { package, version, action, params } => {
            package_request(&package, &version, &action, &params, progress.as_ref()).await
        }
        // `Trust::admit` replaces it with the request derived from the command.
        HelperRequest::Signed { .. } => HelperResponse::failed("internal: signed request not admitted"),
        // One-shot runs never serve shells.
        HelperRequest::Capabilities {} => capabilities(forge_agent::helper::HelperCapabilities::default()).await,
        HelperRequest::ServerPins { .. } => {
            HelperResponse::failed("key announcements are applied by the helper service")
        }
        #[cfg(unix)]
        HelperRequest::ContainerTelemetry { telemetry } => match &ctx.containers {
            Some(c) => data(c.handle(telemetry).await.and_then(|r| Ok(serde_json::to_value(r)?))),
            None => HelperResponse::failed("container telemetry needs `forge-agent-helper serve`"),
        },
        #[cfg(unix)]
        HelperRequest::StackStates {} => data(forge_agent::stacks::compose::states().await),
        #[cfg(not(unix))]
        HelperRequest::StackStates {} => HelperResponse::failed("compose stacks need a Linux node"),
        HelperRequest::EdgeTraffic {} => data(
            tokio::task::spawn_blocking(forge_agent::fabric::traffic::read)
                .await
                .map_err(AgentError::from)
                .and_then(|r| Ok(serde_json::to_value(r?)?)),
        ),
        #[cfg(unix)]
        HelperRequest::AppStates {} => data(forge_agent::apps::app_states().await),
        #[cfg(not(unix))]
        HelperRequest::ContainerExits { .. } => HelperResponse::failed("Docker events need a Linux node"),
        #[cfg(unix)]
        HelperRequest::ContainerExits { after_ms } => {
            data(serde_json::to_value(ctx.docker_events.exits_after(after_ms)).map_err(AgentError::from))
        }
        HelperRequest::SessionCommands { run, after } => {
            data(serde_json::to_value(ctx.commands.after(&run, after)).map_err(AgentError::from))
        }
        #[cfg(not(unix))]
        HelperRequest::AppStates {} => HelperResponse::failed("service containers need a Linux node"),
        #[cfg(not(unix))]
        HelperRequest::ContainerTelemetry { .. } => {
            HelperResponse::failed("containers are not supported on this OS yet")
        }
        // Served on the socket itself by `serve` (it streams).
        HelperRequest::ContainerExec { .. } => {
            HelperResponse::failed("container shells need `forge-agent-helper serve`")
        }
    }
}

pub(crate) fn agent_dir_arg(args: &[String]) -> String {
    args.iter()
        .position(|a| a == "--agent-dir")
        .and_then(|i| args.get(i + 1))
        .map_or("/var/lib/forge-agent", String::as_str)
        .to_owned()
}
