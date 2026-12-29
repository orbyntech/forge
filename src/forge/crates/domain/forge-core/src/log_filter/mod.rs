//! The log search language (D-345): free words and SQL-like conditions such
//! as `Customer = 'acme' AND (StatusCode >= 500 OR NOT Path LIKE '/health%')`.
//!
//! [`parse`] turns the text of the search box into a [`LogExpr`], the one
//! form every analytics engine compiles or evaluates. [`LogExpr::matches`]
//! defines what an expression means; the SQL of the engines follows it.
//! Pure: no I/O.

mod compare;
mod error;
mod eval;
mod expr;
mod facets;
mod fields;
mod lexer;
mod moment;
mod parser;
mod time_text;
mod values;

pub use error::FilterError;
pub use expr::{Cmp, LogExpr, Operand, PlaceKind, PropertyName, Test, TextColumn, TimeColumn};
pub use facets::{MAX_FACET_VALUES, MAX_FACETS, PropertyFacet, PropertyKind, ValueCount, facets};
pub use moment::ReaderClock;
pub use parser::{MAX_CONDITIONS, MAX_DEPTH, MAX_FILTER_CHARS, parse};
pub use values::{
    CountedValue, MAX_COUNTED_CHARS, MAX_VALUES, NotCountable, ValueCounts, ValueField, ValueSource, value_of,
};

#[cfg(test)]
mod tests;
