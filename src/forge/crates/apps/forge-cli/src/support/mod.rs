//! Code several command groups share: output, confirmation and lookup
//! helpers, resolving services and stacks, request bodies and inputs, token
//! bodies, waiting for jobs, the container flags and the WebSocket client.

pub(crate) mod age;
pub(crate) mod bodies;
mod confirm_delete;
pub(crate) mod container;
mod export_file;
mod helpers;
pub(crate) mod input;
pub(crate) mod jobs;
pub(crate) mod lookup;
pub(crate) mod resolve;
pub(crate) mod tokens;
mod ws;

pub(crate) use confirm_delete::{DeletePrompt, confirm_delete, open_terminal};
pub(crate) use export_file::save_export;
pub(crate) use helpers::*;
pub(crate) use jobs::*;
pub(crate) use ws::*;
