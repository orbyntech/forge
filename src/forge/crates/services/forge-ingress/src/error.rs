//! The ingress services' error: the domain errors, plus the bad requests the
//! API has always answered with 400 (a [`DomainError::Invalid`] is a 422).

use forge_core::DomainError;

/// Why an ingress use case failed.
#[derive(Debug, thiserror::Error)]
pub enum IngressError {
    /// The request is malformed or names something unusable: a 400.
    #[error("{0}")]
    BadRequest(String),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

impl IngressError {
    /// A [`IngressError::BadRequest`].
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }
}

/// The result of an ingress use case.
pub type IngressResult<T> = Result<T, IngressError>;
