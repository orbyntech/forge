//! Admission and execution of one signed command.

use std::sync::PoisonError;

use forge_core::Clock;
use forge_proto::messages::{CommandResult, SignedCommand};

use super::{Agent, QUICK_WAIT};
use crate::executor::CommandError;

impl Agent {
    /// Verifies, checks policy, executes. Returns `None` for commands whose
    /// signature fails: their operation id cannot be trusted.
    pub(super) async fn handle(&self, cmd: &SignedCommand) -> Option<CommandResult> {
        let body = match self.verifier.verify(cmd, self.clock.now()) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(error = %e, "rejected command");
                return None;
            }
        };

        let command = body.command.as_ref()?;
        let fail = |error: String| CommandResult {
            operation_id: body.operation_id.clone(),
            ok: false,
            output: String::new(),
            error,
            error_code: String::new(),
        };

        if let Err(e) = self.policy.check(command) {
            tracing::warn!(op = %body.operation_id, principal = %body.principal, "{e}");

            // An update this node's policy does not allow needs a reinstall
            // or a policy change: the control plane skips the node.
            if matches!(command, forge_proto::Command::AgentUpdate(_)) {
                return Some(CommandResult {
                    error_code: forge_proto::messages::RefusalCode::Unsupported.as_str().into(),
                    ..fail(e.into())
                });
            }

            return Some(fail(e.into()));
        }

        tracing::info!(op = %body.operation_id, command = command.name(), principal = %body.principal, "executing command");

        let to_result = |r: Result<serde_json::Value, String>, op: String| match r {
            Ok(v) => CommandResult { operation_id: op, ok: true, output: v.to_string(), ..Default::default() },
            Err(e) => CommandResult { operation_id: op, ok: false, error: e, ..Default::default() },
        };

        // Reads leave the containers as they are; everything else may not.
        if !matches!(
            command,
            forge_proto::Command::Ping(_)
                | forge_proto::Command::CollectFacts(_)
                | forge_proto::Command::ServiceStatus(_)
                | forge_proto::Command::NetProbe(_)
                | forge_proto::Command::ProcessList(_)
                | forge_proto::Command::TunnelOpen(_)
                | forge_proto::Command::HostNames(_)
        ) {
            self.recheck_containers.store(true, std::sync::atomic::Ordering::Relaxed);
        }

        let long_running = match command {
            forge_proto::Command::PackageAction(_) => true,
            forge_proto::Command::ContainerAction(c) => c.op == "pull",
            forge_proto::Command::AppAction(a) => matches!(a.action.as_str(), "deploy" | "follow"),
            forge_proto::Command::SiteAction(s) => matches!(s.action.as_str(), "apply" | "renew"),
            // File operations range from a listing to a 1 GiB copy or a 50 s
            // search: never let them hold up heartbeats or other commands.
            forge_proto::Command::FileAction(_) => true,
            // Right after the start this waits for the helper.
            forge_proto::Command::CollectFacts(_) => true,
            // Compose deploys pull images and wait for health checks.
            forge_proto::Command::StackAction(_) => true,
            // Restarting dockerd can take a minute.
            forge_proto::Command::DockerTlsAction(_) => true,
            // Joining a swarm waits for the managers' consensus.
            forge_proto::Command::SwarmAction(_) => true,
            // Pulls, pushes and prunes move layers.
            forge_proto::Command::DockerAction(_) => true,
            _ => false,
        };

        // Port tunnels (D-091) run in the agent itself: dial a local port,
        // then stream to the control plane. In the background, so a slow dial
        // never holds up other commands; the result follows on a heartbeat.
        if let forge_proto::Command::TunnelOpen(t) = command {
            let (t, endpoint, tls, tx, op) = (
                t.clone(),
                self.link.endpoint().clone(),
                self.link.tls(),
                self.background.0.clone(),
                body.operation_id,
            );
            tokio::spawn(async move {
                let r = crate::tunnel::open(t, endpoint, tls).await;
                if let Err(e) = &r {
                    tracing::warn!(op = %op, error = %e, "tunnel connection refused");
                }

                let _ = tx.send(to_result(r.map_err(String::from), op));
            });

            return None;
        }

        // Container shells (D-114): checked here, then the helper starts the
        // exec and the agent dials back in the background.
        if let forge_proto::Command::ContainerExecOpen(x) = command {
            let checked = crate::container_exec::validate_open(x, crate::tunnel::now_ms())
                .and_then(|_| crate::container_exec::Slot::take(&self.exec_shells, crate::container_exec::MAX_EXEC));

            let slot = match checked {
                Ok(s) => s,
                Err(e) => return Some(fail(e.into())),
            };

            let (x, endpoint, tls, tx, op, exec, signed) = (
                x.clone(),
                self.link.endpoint().clone(),
                self.link.tls(),
                self.background.0.clone(),
                body.operation_id,
                self.executor.clone(),
                cmd.clone(),
            );
            tokio::spawn(async move {
                let pipe = exec.open_exec(&signed).await;
                let r = crate::exec_stream::run(x, pipe, slot, endpoint, tls).await;
                if let Err(e) = &r {
                    tracing::warn!(op = %op, error = %e, "container shell not opened");
                }

                let _ = tx.send(to_result(r.map_err(String::from), op));
            });

            return None;
        }

        // Stop a running background operation: its task is dropped, which
        // closes the helper connection, and the helper kills the recipe's
        // whole process group.
        if let forge_proto::Command::CancelAction(c) = command {
            let handle = self.running.lock().unwrap_or_else(PoisonError::into_inner).remove(&c.operation_id);
            let found = handle.is_some();

            if let Some(h) = handle {
                h.abort();
                let _ = self.background.0.send(CommandResult {
                    operation_id: c.operation_id.clone(),
                    ok: false,
                    output: String::new(),
                    error: "cancelled".into(),
                    error_code: String::new(),
                });
            }

            return Some(to_result(Ok(serde_json::json!({ "cancelled": found })), body.operation_id));
        }

        if long_running {
            // Installs take minutes: run them in the background so heartbeats
            // (and other commands) keep flowing; report on a later heartbeat.
            let (exec, tx, cmd, op, signed) =
                (self.executor.clone(), self.background.0.clone(), command.clone(), body.operation_id, cmd.clone());
            let running = self.running.clone();
            let key = op.clone();

            // File operations are mostly quick (an upload chunk, a read, a
            // listing): wait briefly so the answer goes back on the very next
            // heartbeat instead of after the server's hold. A transfer is a
            // chain of such operations, so this sets its speed (issue #15).
            // Anything slower carries on in the background as before.
            // Docker and Swarm commands are the same: mostly reads and small
            // changes (lists, inspects, node updates) that a person waits
            // for; pulls, pushes and joins carry on in the background.
            let quick = matches!(
                command,
                forge_proto::Command::FileAction(_)
                    | forge_proto::Command::DockerAction(_)
                    | forge_proto::Command::SwarmAction(_)
            );
            let (quick_tx, quick_rx) = tokio::sync::oneshot::channel::<CommandResult>();
            let task = tokio::spawn(async move {
                let r = crate::progress::scope(op.clone(), exec.execute_coded(&cmd, &signed)).await;

                running.lock().unwrap_or_else(PoisonError::into_inner).remove(&op);

                let result = coded_result(r, op);

                // Nobody waits any more (timed out, or not a quick one).
                if let Err(result) = quick_tx.send(result) {
                    let _ = tx.send(result);
                }
            });

            // A panic elsewhere must not stop cancel from finding the task
            {
                let mut m = self.running.lock().unwrap_or_else(PoisonError::into_inner);
                m.retain(|_, h| !h.is_finished());
                m.insert(key, task.abort_handle());
            }

            if quick && let Ok(Ok(result)) = tokio::time::timeout(QUICK_WAIT, quick_rx).await {
                return Some(result);
            }

            return None;
        }

        Some(coded_result(self.executor.execute_coded(command, cmd).await, body.operation_id))
    }
}

/// The answer for an executed command. Refusal codes (agent updates, fabric
/// actions) go back in `error_code`, so the control plane does not retry
/// them (#294).
fn coded_result(r: Result<serde_json::Value, CommandError>, operation_id: String) -> CommandResult {
    match r {
        Ok(v) => CommandResult { operation_id, ok: true, output: v.to_string(), ..Default::default() },
        Err(e) => CommandResult {
            operation_id,
            ok: false,
            error: e.message,
            error_code: e.code.map(|c| c.as_str().to_owned()).unwrap_or_default(),
            ..Default::default()
        },
    }
}

#[cfg(test)]
#[path = "commands/tests.rs"]
mod tests;
