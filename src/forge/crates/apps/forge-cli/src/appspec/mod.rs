//! Request bodies of `forge services create | update | place`, built from flags.
//!
//! A definition is the REST service body (`AppInput`). `create` and
//! `update` start from `--file` when it is given, else (update) from the
//! stored definition, and the flags change single fields of it. Secret
//! values come from stdin or a file, never from the command line.

mod apply;
mod definition;
mod fields;
mod flags;
mod placement;
mod secrets;

#[cfg(test)]
mod tests;

use fields::*;

pub use apply::*;
pub use definition::*;
pub use flags::*;
pub use placement::*;
pub use secrets::*;
