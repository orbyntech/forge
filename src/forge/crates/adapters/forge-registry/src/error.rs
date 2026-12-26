//! Why a registry could not be asked, or did not answer.

use forge_core::DomainError;
use reqwest::StatusCode;

/// Host names and repositories only: never a credential or a token.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("the image is pinned to a digest; watch a tag such as :latest")]
    PinnedToDigest,
    #[error("`{0}` is not an image reference with a tag")]
    NotAnImage(String),
    #[error(
        "Forge asks only Docker Hub, ghcr.io, quay.io, mcr.microsoft.com and registries stored in Forge; add {0} under Registries first"
    )]
    UnknownRegistry(String),
    #[error("{host}: {source}")]
    Request { host: String, source: reqwest::Error },
    #[error("{0} asked for credentials it did not describe")]
    Challenge(String),
    #[error("{host}: token: {status}")]
    TokenRefused { host: String, status: StatusCode },
    #[error("{host}: token: {source}")]
    Token { host: String, source: reqwest::Error },
    #[error("{host} answered {status} for {what}")]
    Status { host: String, status: StatusCode, what: String },
    #[error("{host} named no digest for {what}")]
    NoDigest { host: String, what: String },
    #[error("the registry client is shutting down")]
    Closed,
}

impl RegistryError {
    pub(crate) fn request(host: &str) -> impl FnOnce(reqwest::Error) -> Self {
        let host = host.to_owned();

        move |source| Self::Request { host, source }
    }

    pub(crate) fn token(host: &str) -> impl FnOnce(reqwest::Error) -> Self {
        let host = host.to_owned();

        move |source| match source.status() {
            Some(status) => Self::TokenRefused { host, status },
            None => Self::Token { host, source },
        }
    }
}

/// A tag watch stores the reason as text.
impl From<RegistryError> for String {
    fn from(e: RegistryError) -> Self {
        e.to_string()
    }
}

impl From<RegistryError> for DomainError {
    fn from(e: RegistryError) -> Self {
        match e {
            RegistryError::PinnedToDigest | RegistryError::NotAnImage(_) | RegistryError::UnknownRegistry(_) => {
                Self::Invalid(e.to_string())
            }
            _ => Self::Internal(e.to_string()),
        }
    }
}
