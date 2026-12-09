//! The closed set of Docker Engine operations and their argument checks.

use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};

/// Closed set of Docker Engine operations (see `crate::docker`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ContainerOp {
    Info,
    List,
    Images,
    Inspect {
        id: String,
        /// Also return environment values (a signed, MFA-guarded command on
        /// the server side); names only when false.
        #[serde(default)]
        reveal_env: bool,
    },
    Start {
        id: String,
    },
    Stop {
        id: String,
    },
    Restart {
        id: String,
    },
    Remove {
        id: String,
    },
    Logs {
        id: String,
        tail: u32,
        /// Only lines after this Unix time (decimal seconds); live follow.
        #[serde(default)]
        since: Option<String>,
    },
    Stats {
        id: String,
    },
    /// Network addresses and resources of several containers in one call.
    Runtime {
        ids: Vec<String>,
    },
    Pull {
        image: String,
    },
}

/// A decimal Unix time: `1731234567` or `1731234567.123456789`.
#[must_use]
pub fn valid_since(s: &str) -> bool {
    let (secs, frac) = s.split_once('.').unwrap_or((s, ""));
    !secs.is_empty()
        && s.len() <= 24
        && secs.bytes().all(|b| b.is_ascii_digit())
        && frac.bytes().all(|b| b.is_ascii_digit())
}

/// Container ids and names: `[A-Za-z0-9][A-Za-z0-9_.-]{0,127}`.
#[must_use]
pub fn valid_container_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// Image references: `registry/name:tag` or `name@sha256:...`.
#[must_use]
pub fn valid_image(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b':' | b'.' | b'_' | b'-' | b'@'))
}

impl ContainerOp {
    pub fn validate(&self) -> AgentResult<()> {
        match self {
            Self::Info | Self::List | Self::Images => Ok(()),
            Self::Inspect { id, .. }
            | Self::Start { id }
            | Self::Stop { id }
            | Self::Restart { id }
            | Self::Remove { id }
            | Self::Stats { id } => {
                if valid_container_id(id) {
                    Ok(())
                } else {
                    Err(AgentError::invalid(format!("invalid container id `{id}`")))
                }
            }
            Self::Runtime { ids } => {
                if ids.is_empty() || ids.len() > forge_proto::messages::MAX_RUNTIME_IDS {
                    Err(AgentError::invalid(format!(
                        "runtime reads 1 to {} containers",
                        forge_proto::messages::MAX_RUNTIME_IDS
                    )))
                } else if let Some(bad) = ids.iter().find(|i| !valid_container_id(i)) {
                    Err(AgentError::invalid(format!("invalid container id `{bad}`")))
                } else {
                    Ok(())
                }
            }
            Self::Logs { id, tail, since } => {
                if !valid_container_id(id) {
                    Err(AgentError::invalid(format!("invalid container id `{id}`")))
                } else if since.as_deref().is_some_and(|s| !valid_since(s)) {
                    Err(AgentError::invalid("`since` must be a Unix time in seconds"))
                } else if *tail == 0 || *tail > 5000 {
                    Err(AgentError::invalid("tail must be 1-5000 lines"))
                } else {
                    Ok(())
                }
            }
            Self::Pull { image } => {
                if valid_image(image) {
                    Ok(())
                } else {
                    Err(AgentError::invalid(format!("invalid image reference `{image}`")))
                }
            }
        }
    }

    /// The operation of a wire command: `runtime` takes its `ids`, every
    /// other operation the single-container fields.
    pub fn from_action(c: &forge_proto::messages::ContainerAction) -> AgentResult<Self> {
        if c.op != "runtime" {
            return Self::from_wire(&c.op, &c.id, &c.image, c.tail, &c.since, c.reveal_env);
        }

        let v = Self::Runtime { ids: c.ids.clone() };
        v.validate()?;

        Ok(v)
    }

    /// Builds an operation from the wire command's fields.
    pub fn from_wire(op: &str, id: &str, image: &str, tail: u32, since: &str, reveal_env: bool) -> AgentResult<Self> {
        let id = id.to_owned();

        let v = match op {
            "info" => Self::Info,
            "list" => Self::List,
            "images" => Self::Images,
            "inspect" => Self::Inspect { id, reveal_env },
            "start" => Self::Start { id },
            "stop" => Self::Stop { id },
            "restart" => Self::Restart { id },
            "remove" => Self::Remove { id },
            "logs" => Self::Logs {
                id,
                tail: if tail == 0 { 200 } else { tail },
                since: (!since.is_empty()).then(|| since.to_owned()),
            },
            "stats" => Self::Stats { id },
            "pull" => Self::Pull { image: image.to_owned() },
            other => return Err(AgentError::invalid(format!("unknown container operation `{other}`"))),
        };

        v.validate()?;

        Ok(v)
    }
}
