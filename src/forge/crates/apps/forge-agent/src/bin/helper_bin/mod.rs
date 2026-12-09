//! The root helper's request handling and socket server, used by `main`.

mod answers;
mod dispatch;
mod requests;
#[cfg(unix)]
mod serve;
mod trust;

pub(crate) use answers::*;
pub(crate) use dispatch::*;
use requests::*;
#[cfg(unix)]
pub(crate) use serve::*;
pub(crate) use trust::*;
