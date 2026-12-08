//! HTTP client for the Forge API: bearer auth, token refresh, typed errors.
//!
//! Redirects are never followed (an `Authorization` header must not travel
//! to another origin). Access tokens are refreshed shortly before expiry and
//! once after a 401, under the config lock so parallel `forge` processes do
//! not race on the rotating refresh token.
//!
//! Every mutation carries an `Idempotency-Key` (D-074). The same key is sent
//! again on the refresh, step-up and transport retries, so the server runs
//! the change at most once.

mod auth;
mod client;
mod request;
mod transport;

pub use auth::*;
pub use client::*;
pub use transport::*;
