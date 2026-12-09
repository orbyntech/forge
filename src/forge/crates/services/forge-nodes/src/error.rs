//! The nodes services' error: the domain errors, plus the bad requests the
//! API has always answered with 400 (a [`DomainError::Invalid`] is a 422).

use forge_core::DomainError;

/// Why a nodes use case failed.
#[derive(Debug, thiserror::Error)]
pub enum NodesError {
    /// The request is malformed or names something unusable: a 400.
    #[error("{0}")]
    BadRequest(String),
    /// Too many attempts: a 429.
    #[error("{0}")]
    Throttled(String),
    /// Some nodes of a batch were refused: `cause` is the first refusal,
    /// answered with its own status and the count added to its text.
    #[error("{cause} ({refused} of {of} nodes refused)")]
    NodesRefused { cause: DomainError, refused: usize, of: usize },
    #[error(transparent)]
    Domain(#[from] DomainError),
}

impl NodesError {
    /// A [`NodesError::BadRequest`].
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }
}

/// The result of a nodes use case.
pub type NodesResult<T> = Result<T, NodesError>;
