//! SFTP requests mapped to file-service operations.
//!
//! The client sees a virtual tree: `/` lists the grant's roots by name, and
//! `/<root>/…` is a path inside that root. Paths from the client are
//! normalised lexically (`.` and `..` cannot climb above `/`); the file
//! service and the node then validate and confine them like any other.

mod error;
mod handler;
mod paths;
mod session;

#[cfg(test)]
mod tests;

pub(crate) use session::*;
