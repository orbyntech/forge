//! Parsing, validation and derivation of helper requests, and which may run unsigned.

use crate::error::{AgentError, AgentResult};
use crate::service::valid_service_name;

use super::{ContainerOp, HelperRequest, MAX_REQUEST_BYTES};

impl HelperRequest {
    /// Parses and validates a request line.
    pub fn parse(line: &str) -> AgentResult<Self> {
        if line.len() > MAX_REQUEST_BYTES {
            return Err(AgentError::invalid("request too large"));
        }

        let req: Self = serde_json::from_str(line).map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;

        req.validate()
    }

    /// Checks a request's arguments (also for requests derived from a signed
    /// command).
    pub fn validate(self) -> AgentResult<Self> {
        let req = self;
        match &req {
            Self::RestartService { name } | Self::ServiceStatus { name } if !valid_service_name(name) => {
                Err(AgentError::invalid(format!("rejected: invalid service name `{name}`")))
            }
            Self::Container { container } => {
                container.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Site { action, spec } => {
                if !matches!(
                    action.as_str(),
                    "apply" | "remove" | "status" | "renew" | "clear_cache" | "access_log" | "error_log"
                ) {
                    return Err(AgentError::invalid(format!("rejected: unknown site action `{action}`")));
                }

                spec.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Dns { dns } => {
                dns.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Ingress { ingress } => {
                ingress.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Fabric { fabric } => {
                fabric.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Files { files } => {
                files.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Stack { stack } => {
                stack.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::DockerTls { docker_tls } => {
                docker_tls.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Swarm { swarm } => {
                swarm.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Docker { docker } => {
                docker.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Process { process } => {
                process.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Names { suffix, entries, records, .. } => {
                crate::fabric::host_names::check_list(suffix, entries)
                    .map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;

                if let Some(r) = records {
                    crate::fabric::host_names::check_records(suffix, r)
                        .map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                }

                Ok(req)
            }
            Self::HealthPolicy { health, .. } => {
                if !forge_catalog::apps::valid_slug(&health.environment, 40)
                    || !forge_catalog::apps::valid_slug(&health.name, 40)
                {
                    return Err(AgentError::invalid("rejected: invalid app name"));
                }

                if let Some(e) = health.policy.validate().first() {
                    return Err(AgentError::invalid(format!(
                        "rejected: invalid health policy: {}: {}",
                        e.field, e.message
                    )));
                }

                Ok(req)
            }
            Self::ContainerExec { exec } => {
                exec.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::HealthCheck { check } => {
                check.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::ContainerTelemetry { telemetry } => {
                telemetry.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::ContainerState { name } if !valid_app_container(name) => {
                Err(AgentError::invalid(format!("rejected: `{name}` is not a Forge app container")))
            }
            Self::TerminalAccount { name, .. } if !crate::terminal_accounts::valid_account_name(name) => {
                Err(AgentError::invalid(format!("rejected: `{name}` is not an allowed terminal account name")))
            }
            Self::App { action, spec, registry_auth, .. } => {
                if !forge_catalog::apps::APP_ACTIONS.contains(&action.as_str())
                    && !forge_catalog::apps::ROLLOUT_ACTIONS.contains(&action.as_str())
                {
                    return Err(AgentError::invalid(format!("rejected: unknown app action `{action}`")));
                }

                if registry_auth.as_ref().is_some_and(|a| !a.valid()) {
                    return Err(AgentError::invalid("rejected: invalid registry credential"));
                }

                spec.validate().map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            Self::Package { package, version, action, params } => {
                forge_catalog::validate(package, version, action, params)
                    .map_err(|e| AgentError::invalid(format!("rejected: {e}")))?;
                Ok(req)
            }
            _ => Ok(req),
        }
    }

    /// The privileged request a command needs, validated; `None` for
    /// commands the agent runs itself (ping, facts, probes, processes). The
    /// single translation used by the agent and, for signed commands, by the
    /// helper.
    pub fn from_command(cmd: &forge_proto::Command) -> AgentResult<Option<Self>> {
        use forge_proto::Command as C;

        let req = match cmd {
            C::PackageAction(p) => Self::Package {
                package: p.package.clone(),
                version: p.version.clone(),
                action: p.action.clone(),
                params: p.params.clone(),
            },
            // The health policy travels as an app command (D-105); its
            // spec is an `ApplySpec`, not an app.
            C::AppAction(a) if a.action == forge_catalog::health::APPLY_ACTION => Self::HealthPolicy {
                health: Box::new(
                    serde_json::from_str(&a.spec_json)
                        .map_err(|e| AgentError::invalid(format!("invalid health spec: {e}")))?,
                ),
                // `Trust::admit` sets it from the signed body.
                issued_at_ms: 0,
            },
            C::AppAction(a) => Self::App {
                action: a.action.clone(),
                spec: Box::new(
                    serde_json::from_str(&a.spec_json)
                        .map_err(|e| AgentError::invalid(format!("invalid app spec: {e}")))?,
                ),
                tail: a.tail,
                cursor: a.cursor.clone(),
                registry_auth: Some(&a.registry_auth)
                    .filter(|r| !r.is_empty())
                    .map(|r| forge_catalog::swarm::RegistryAuth(r.clone())),
            },
            C::SiteAction(s) => Self::Site {
                action: s.action.clone(),
                spec: Box::new(
                    serde_json::from_str(&s.spec_json)
                        .map_err(|e| AgentError::invalid(format!("invalid site: {e}")))?,
                ),
            },
            C::DnsAction(d) => Self::Dns {
                dns: serde_json::from_str(&d.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid DNS operation: {e}")))?,
            },
            C::IngressAction(i) => Self::Ingress {
                ingress: serde_json::from_str(&i.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid ingress operation: {e}")))?,
            },
            C::AgentUpdate(u) => {
                let update = crate::updates::self_update::UpdateSpec {
                    version: u.version.clone(),
                    download_base: u.download_base.clone(),
                    arch: u.arch.clone(),
                    agent_sha256: u.agent_sha256.clone(),
                    helper_sha256: u.helper_sha256.clone(),
                    allow_downgrade: u.allow_downgrade,
                    dns_sha256: Some(u.dns_sha256.clone()).filter(|s| !s.is_empty()),
                };
                crate::updates::self_update::validate(&update)?;
                Self::UpdateAgent { update }
            }
            C::FileAction(f) => Self::Files {
                files: serde_json::from_str(&f.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid file operation: {e}")))?,
            },
            C::StackAction(s) => Self::Stack {
                stack: serde_json::from_str(&s.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid stack operation: {e}")))?,
            },
            C::DockerTlsAction(d) => Self::DockerTls {
                docker_tls: serde_json::from_str(&d.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid Docker TLS operation: {e}")))?,
            },
            C::DockerAction(d) => Self::Docker {
                docker: serde_json::from_str(&d.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid Docker operation: {e}")))?,
            },
            C::SwarmAction(s) => Self::Swarm {
                swarm: serde_json::from_str(&s.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid swarm operation: {e}")))?,
            },
            C::TerminalAccount(t) => Self::TerminalAccount { name: t.name.clone(), sudo: t.sudo },
            C::ProcessAction(p) => Self::Process { process: crate::telemetry::processes::ProcessOp::from_wire(p)? },
            C::HostNames(h) => Self::Names {
                suffix: h.suffix.clone(),
                entries: serde_json::from_str(&h.entries_json)
                    .map_err(|e| AgentError::invalid(format!("invalid name list: {e}")))?,
                containers: h.containers,
                records: if h.records_json.is_empty() {
                    None
                } else {
                    Some(
                        serde_json::from_str(&h.records_json)
                            .map_err(|e| AgentError::invalid(format!("invalid records: {e}")))?,
                    )
                },
            },
            C::FabricAction(f) => Self::Fabric {
                fabric: serde_json::from_str(&f.op_json)
                    .map_err(|e| AgentError::invalid(format!("invalid fabric operation: {e}")))?,
            },
            C::ContainerAction(c) => Self::Container { container: ContainerOp::from_action(c)? },
            C::ContainerExecOpen(x) => Self::ContainerExec { exec: crate::container_exec::ExecSpec::from_wire(x) },
            C::Ping(_)
            | C::CollectFacts(_)
            | C::ServiceStatus(_)
            | C::NetProbe(_)
            | C::CancelAction(_)
            | C::TunnelOpen(_)
            | C::ProcessList(_) => return Ok(None),
        };

        req.validate().map(Some)
    }

    /// Whether the helper runs this request without a signed command once it
    /// has pinned Forge's key (D-068): the agent's own confirmation after a
    /// self-update, which no command carries, and two read-only lookups the
    /// agent needs on its own: login accounts, and a Forge app container's
    /// run state for health checks (`forge-app-*` only, four fields). And
    /// one request that runs code: a command check named by reference
    /// (D-111), which the helper finds in the policy Forge signed and runs
    /// as the app's own account or in its container.
    #[must_use]
    pub fn allowed_unsigned(&self) -> bool {
        matches!(
            self,
            Self::ConfirmUpdate {}
                | Self::ServerPins { .. }
                | Self::LoginAccounts {}
                | Self::PrivilegedAccounts {}
                | Self::DirectLogins {}
                | Self::Capabilities {}
                | Self::ContainerState { .. }
                | Self::HealthCheck { .. }
                | Self::ContainerTelemetry { .. }
                | Self::StackStates {}
                | Self::EdgeTraffic {}
                | Self::AppStates {}
                | Self::ContainerExits { .. }
                | Self::SessionCommands { .. }
        )
    }
}

/// A Forge app container name: `forge-app-` followed by `<ns>-<app>` slug
/// characters (`[a-z0-9-]`), at most 100 bytes.
#[must_use]
pub fn valid_app_container(name: &str) -> bool {
    name.len() <= 100
        && name.strip_prefix("forge-app-").is_some_and(|rest| {
            !rest.is_empty()
                && !rest.starts_with('-')
                && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}
