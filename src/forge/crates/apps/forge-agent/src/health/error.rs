//! The health feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type, and
//! `From<HealthError> for AgentError` gives it the same kind it had then,
//! so the control plane and the check results see no change. A header is
//! named in a refusal; its value, which may come from the vault, never is.

use std::io;

use crate::error::AgentError;

/// A refused health policy, or a failed HTTP probe request.
#[derive(Debug, thiserror::Error)]
pub enum HealthError {
    /// The agent was started without a health folder.
    #[error("health checks are not set up on this agent")]
    NotSetUp,
    /// The pushed policy is not a valid `ApplySpec`.
    #[error("invalid health spec: {0}")]
    BadSpec(#[source] serde_json::Error),
    /// The environment or app name is not a slug.
    #[error("invalid app name")]
    BadAppName,
    /// The adopted unit is not one Forge may adopt.
    #[error("the unit is not one Forge can adopt")]
    BadUnit,
    /// The policy failed validation; the first problem found.
    #[error("invalid health policy: {field}: {message}")]
    BadPolicy { field: String, message: String },
    /// The app has no descriptor on this node.
    #[error("{environment}/{name} is not deployed on this node")]
    NotDeployed { environment: String, name: String },
    /// The descriptor could not be written.
    #[error("saving the health policy: {0}")]
    Save(#[source] io::Error),
    /// The probe's path could split or break the request line.
    #[error("the path is not valid")]
    BadPath,
    /// A vault-backed header has no resolved value for it.
    #[error("header `{header}` has no value from the vault")]
    NoVaultValue { header: String },
    /// A header has neither a value nor a vault reference.
    #[error("header `{header}` has no value")]
    NoHeaderValue { header: String },
    /// A header's name is not a token, or its value could add a line.
    #[error("header `{header}` is not valid")]
    BadHeader { header: String },
    /// Writing the request to the connection failed.
    #[error("sending the request: {0}")]
    Send(#[source] io::Error),
    /// Reading the status line failed.
    #[error("reading the answer: {0}")]
    Read(#[source] io::Error),
    /// The answer does not start with an HTTP/1 status line.
    #[error("the answer is not HTTP")]
    NotHttp,
}

/// A result whose error is a [`HealthError`].
pub type HealthResult<T> = Result<T, HealthError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<HealthError> for AgentError {
    fn from(e: HealthError) -> Self {
        use HealthError as H;

        let text = e.to_string();

        match e {
            H::BadSpec(_)
            | H::BadAppName
            | H::BadUnit
            | H::BadPolicy { .. }
            | H::BadPath
            | H::NoVaultValue { .. }
            | H::NoHeaderValue { .. }
            | H::BadHeader { .. } => Self::Invalid(text),
            H::NotDeployed { .. } => Self::NotFound(text),
            H::NotSetUp | H::Save(_) | H::Send(_) | H::Read(_) | H::NotHttp => Self::Failed(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::seen;

    /// Every variant reaches the control plane with the kind and text the
    /// agent reported before the feature had its own type.
    #[test]
    fn each_variant_keeps_its_kind_and_text() {
        let io_err = || io::Error::from_raw_os_error(2);
        let gone = io_err().to_string();
        let json = || serde_json::from_str::<u8>("x").unwrap_err();
        let bad_json = json().to_string();
        let s = String::from;
        let cases: Vec<(HealthError, &str, String)> = vec![
            (HealthError::NotSetUp, "Failed", s("health checks are not set up on this agent")),
            (HealthError::BadSpec(json()), "Invalid", format!("invalid health spec: {bad_json}")),
            (HealthError::BadAppName, "Invalid", s("invalid app name")),
            (HealthError::BadUnit, "Invalid", s("the unit is not one Forge can adopt")),
            (
                HealthError::BadPolicy { field: s("liveness[0].probe.port"), message: s("must be 1-65535") },
                "Invalid",
                s("invalid health policy: liveness[0].probe.port: must be 1-65535"),
            ),
            (
                HealthError::NotDeployed { environment: s("uat"), name: s("api") },
                "NotFound",
                s("uat/api is not deployed on this node"),
            ),
            (HealthError::Save(io_err()), "Failed", format!("saving the health policy: {gone}")),
            (HealthError::BadPath, "Invalid", s("the path is not valid")),
            (
                HealthError::NoVaultValue { header: s("Authorization") },
                "Invalid",
                s("header `Authorization` has no value from the vault"),
            ),
            (HealthError::NoHeaderValue { header: s("X-A") }, "Invalid", s("header `X-A` has no value")),
            (HealthError::BadHeader { header: s("X-A") }, "Invalid", s("header `X-A` is not valid")),
            (HealthError::Send(io_err()), "Failed", format!("sending the request: {gone}")),
            (HealthError::Read(io_err()), "Failed", format!("reading the answer: {gone}")),
            (HealthError::NotHttp, "Failed", s("the answer is not HTTP")),
        ];

        for (e, kind, text) in cases {
            assert_eq!(e.to_string(), text);
            assert_eq!(seen(e), (kind, text));
        }
    }
}
