//! The root helper's Unix socket server and its peer checks.

use forge_agent::helper::{HelperRequest, HelperResponse};
use forge_agent::helper_trust::{self, Trust};
use forge_core::{Clock, SystemClock};

use super::{AGENT_DIR, Ctx, capabilities, handle, server_pins};

#[cfg(unix)]
pub(crate) async fn serve(agent_dir: &str) -> std::io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    use forge_agent::helper::SOCKET;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    // The agent's state directory is owned by the unprivileged agent user.
    let meta = std::fs::metadata(agent_dir)?;
    let _ = AGENT_DIR.set(std::path::PathBuf::from(agent_dir));

    // Self-update: roll back if a new agent never confirms (issue #4).
    // A swap a crash interrupted is finished or undone before the watchdog
    // looks at the pending marker.
    {
        let dir = std::path::PathBuf::from(agent_dir);

        // Logged inside; nothing else to do here either way.
        let _ = tokio::task::spawn_blocking(move || forge_agent::updates::self_update::recover(&dir)).await;
    }

    tokio::spawn(forge_agent::updates::self_update::watchdog(std::path::PathBuf::from(agent_dir)));
    let (agent_uid, agent_gid) = (meta.uid(), meta.gid());

    // Forge's command key and this node's id, pinned in the helper's
    // root-only folder (on first use for nodes enrolled before D-068).
    let trust = std::sync::Arc::new(Trust::open(
        &helper_trust::state_dir(),
        std::path::Path::new(agent_dir),
        true,
        SystemClock.now(),
    ));

    match trust.pinned() {
        Some(p) => {
            eprintln!("forge-agent-helper: verifying commands for server {} (pin: {})", p.server_id, p.source);

            // Browser terminal certificates bound to this node (D-069).
            match forge_agent::ssh_principals::ensure(&p.server_id).await {
                Ok(true) => eprintln!("forge-agent-helper: sshd now accepts only certificates for this node"),
                Ok(false) => {}
                Err(e) => eprintln!("forge-agent-helper: node-bound SSH certificates not set up: {e}"),
            }
        }
        None => eprintln!("forge-agent-helper: no pin; requests are not verified (enroll the node)"),
    }

    // Command health checks: who runs now and what could not be ended (D-111).
    let health = std::sync::Arc::new(forge_agent::health::exec::Runner::new(forge_agent::health::exec::state_dir()));

    // Container shells of this run, counted for the per-node limit (D-114).
    let shells = forge_agent::container_exec::ShellCount::default();

    // The commands of terminals Forge opens (D-325).
    let commands = forge_agent::command_log::CommandLog::default();
    #[cfg(target_os = "linux")]
    commands.start();

    // Docker forgets its events quickly: keep the ones people look for.
    let docker_events = forge_agent::apps::docker_ops::EventLog::default();
    let recorder = docker_events.clone();
    tokio::spawn(async move { recorder.record(std::path::Path::new(forge_agent::docker::SOCKET)).await });

    // Logs and samples of every container; cursors in the root-only folder.
    let ctx = Ctx {
        health,
        containers: Some(forge_agent::telemetry::container_telemetry::Collector::new(
            std::path::Path::new(forge_agent::docker::SOCKET),
            &helper_trust::state_dir(),
        )),
        docker_events,
        commands,
    };
    let _ = std::fs::remove_file(SOCKET);
    let listener = tokio::net::UnixListener::bind(SOCKET)?;
    std::os::unix::fs::chown(SOCKET, Some(0), Some(agent_gid))?;
    std::fs::set_permissions(SOCKET, std::fs::Permissions::from_mode(0o660))?;
    eprintln!("forge-agent-helper: serving on {SOCKET} for uid {agent_uid}");

    loop {
        let (stream, _) = listener.accept().await?;
        let allowed = stream.peer_cred().is_ok_and(|c| c.uid() == 0 || c.uid() == agent_uid);
        let trust = trust.clone();
        let ctx = ctx.clone();
        let shells = shells.clone();
        tokio::spawn(async move {
            let (read, mut write) = stream.into_split();

            let resp = if allowed {
                let mut line = String::new();
                let mut reader = BufReader::new(read.take(forge_agent::helper::MAX_REQUEST_BYTES as u64 + 2));
                match reader.read_line(&mut line).await {
                    Ok(_) => {
                        match HelperRequest::parse(line.trim()).and_then(|req| trust.admit(req, SystemClock.now())) {
                            // A container shell streams frames on this
                            // connection after its answer line (D-114).
                            Ok(HelperRequest::ContainerExec { exec }) => {
                                if !reader.buffer().is_empty() {
                                    let _ = write.write_all(b"{\"ok\":false,\"error\":\"unexpected data\"}\n").await;
                                    return;
                                }

                                let read = reader.into_inner().into_inner();
                                let docker = std::path::Path::new(forge_agent::docker::SOCKET);
                                forge_agent::container_exec::serve(exec, docker, (&shells, &ctx.commands), read, write)
                                    .await;

                                return;
                            }
                            // Shells only with a pin: `admit` refuses them otherwise.
                            Ok(HelperRequest::Capabilities {}) => {
                                capabilities(forge_agent::helper::HelperCapabilities {
                                    container_exec: trust.pinned().is_some(),
                                    command_log: ctx.commands.active(),
                                    ..Default::default()
                                })
                                .await
                            }
                            // Checked against Forge's key, never the agent's word.
                            Ok(HelperRequest::ServerPins { keys }) => server_pins(trust.pinned().cloned(), keys).await,
                            Ok(req) => {
                                // Forward live output lines while the request runs.
                                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                                let work = tokio::spawn(handle(req, Some(tx), ctx));

                                // The agent closing the connection means the
                                // operation was cancelled: stop the work, which
                                // kills the recipe's process group.
                                let disconnected = async {
                                    let mut b = [0u8; 64];

                                    loop {
                                        match reader.read(&mut b).await {
                                            Ok(0) | Err(_) => break,
                                            Ok(_) => {}
                                        }
                                    }
                                };
                                tokio::pin!(disconnected);

                                loop {
                                    tokio::select! {
                                        l = rx.recv() => match l {
                                            Some(l) => {
                                                let progress = forge_agent::helper::Progress { progress: l };
                                                if let Ok(mut out) = serde_json::to_string(&progress) {
                                                    out.push('\n');
                                                    let _ = write.write_all(out.as_bytes()).await;
                                                }
                                            }
                                            None => break,
                                        },
                                        () = &mut disconnected => {
                                            eprintln!("forge-agent-helper: the agent cancelled the operation");
                                            work.abort();
                                            break;
                                        }
                                    }
                                }

                                work.await.unwrap_or_else(|e| {
                                    HelperResponse::failed(if e.is_cancelled() {
                                        "cancelled".to_owned()
                                    } else {
                                        e.to_string()
                                    })
                                })
                            }
                            Err(e) => HelperResponse::failed(e),
                        }
                    }
                    Err(e) => HelperResponse::failed(e.to_string()),
                }
            } else {
                HelperResponse::failed("caller is not the forge-agent user")
            };

            let mut out = serde_json::to_string(&resp).unwrap_or_else(|_| "{\"ok\":false}".into());
            out.push('\n');
            let _ = write.write_all(out.as_bytes()).await;
        });
    }
}
