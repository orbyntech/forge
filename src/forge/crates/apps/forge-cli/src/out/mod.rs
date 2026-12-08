//! Output: human views (tables, key/value), or a versioned machine envelope.
//!
//! Data goes to stdout; prompts, progress and human error text to stderr.
//! With `--output json|yaml|xml`, stdout always holds exactly one document:
//! `{"schema":"forge.cli/v1","result":…}` on success, or
//! `{"schema":"forge.cli/v1","error":{…}}` on failure (the exit code says
//! which). JSON is pretty-printed on a terminal and compact when piped.
//!
//! The default `table` view never prints raw JSON: lists are tables, single
//! objects a key/value view with nested sections and epoch-millisecond
//! timestamps shown as local date-times. Colour (status words, headers, the
//! `error:` prefix) is used only on a terminal, never with `NO_COLOR`, a
//! pipe or a machine format; `--color always|never` overrides. Long human
//! output opens in a pager on a terminal (`$PAGER`, else `less` on Unix and
//! a built-in pager on Windows); `--no-pager` turns it off.

mod human;
mod pager;
mod paging;
mod print;
mod settings;
mod style;
mod table;
mod values;
mod xml;
mod yaml;

#[cfg(test)]
mod tests;

use human::*;
use pager::*;

pub use paging::*;
pub use print::*;
pub use settings::*;
pub use style::*;
pub use table::*;
pub use values::*;
pub use xml::*;
pub use yaml::*;
