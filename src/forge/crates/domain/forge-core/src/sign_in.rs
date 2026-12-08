//! What a request signed in with, and the check long-lived connections
//! (terminals, tunnels) repeat to learn that the sign-in still holds.

use async_trait::async_trait;

use crate::model::Session;

/// What a request signed in with. Code that must tell API keys apart
/// (auditing, revocation, long-lived connections) reads this, never the
/// session hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    /// A session row, by its hash: the console, a bearer sign-in, a
    /// connector, or a webhook's stand-in session.
    Session(String),
    /// A personal API key or service-account token, by its id.
    ApiKey(String),
}

/// Whether a sign-in still holds.
#[async_trait]
pub trait SignInLiveness: Send + Sync + std::fmt::Debug {
    /// Whether `session`, signed in with `sign_in`, is unexpired, its user
    /// enabled, and its session row or API key still there.
    async fn still_signed_in(&self, session: &Session, sign_in: &SignIn) -> bool;
}
