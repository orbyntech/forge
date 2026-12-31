//! Container registries over their HTTP API (`/v2/…`): the digest a tag
//! points at (tag watches, D-195 and D-199) and the tags a repository has
//! (the version catalog, D-323).
//!
//! Requests are HTTPS only. A stored credential goes to the registry itself
//! or to its own token service, never to another host it names.

mod client;
mod error;
mod image_ref;
mod tags;
mod token;

#[cfg(test)]
mod tests;

pub use client::{Credentials, MANIFEST_TYPES, Registry, remote_digest};
pub use error::RegistryError;
pub use image_ref::{ImageRef, registry_allowed};
pub use token::token_url;
