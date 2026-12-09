//! Permissions, owners, ACLs and archives (issue #2, step 6).
//!
//! Everything goes through the confined [`Fs`] backend, so links are never
//! followed and protected paths are refused here exactly as for other
//! operations. Archives are checked entry by entry: names that are absolute
//! or climb with `..` are refused (zip-slip), links and device files are
//! skipped and reported, and the entry count, total size and compression
//! ratio are capped (zip bombs). Extraction writes into a hidden temporary
//! folder next to the destination and renames it into place at the end, so
//! a failed or refused archive leaves nothing behind.

mod compress;
mod entries;
mod extract;
mod perms;
mod streams;
mod temp;

pub(crate) use entries::*;
pub(crate) use perms::*;
use streams::*;
use temp::*;

#[cfg(test)]
mod tests;
