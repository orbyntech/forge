//! `forge nodes files …`: the File Explorer from the command line (issue #2
//! and #5). Every command maps to the same `/api/v1/servers/{id}/files/…`
//! endpoint the console uses, so roots, Cedar permissions, MFA, protected
//! paths and audit apply identically. Paths are relative to a root
//! (`--root`, default: the whole-node root, admins only).

mod bodies;
mod commands;
mod local;
mod paths;
mod roots;
mod run;
mod sftp;
mod trash;
mod views;

#[cfg(test)]
mod tests;

use bodies::*;
pub use commands::*;
use local::*;
use paths::*;
pub use roots::*;
pub use run::*;
pub use sftp::*;
pub use trash::*;
use views::*;
