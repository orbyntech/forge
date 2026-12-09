//! File explorer API: roots, browsing, viewing, downloads, editing, uploads,
//! copy/move/delete, trash, revisions and search on a node.
//!
//! Handlers are thin: every decision (root resolution, Cedar actions,
//! read-only roots, protected paths, upload ownership, audit) is made by
//! [`forge_files::FileService`], which the SFTP gateway uses too. The node
//! enforces confinement and the protected-path policy again.

mod bulk;
mod changing;
mod common;
mod reading;
mod roots;
mod search;
mod sftp;
mod trash;
mod uploads;

#[cfg(test)]
mod tests;

pub use bulk::*;
pub use changing::*;
pub use common::*;
pub use reading::*;
pub use roots::*;
pub use search::*;
pub use sftp::*;
pub use trash::*;
pub use uploads::*;
