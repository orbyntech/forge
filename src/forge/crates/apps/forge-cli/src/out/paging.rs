//! List paging flags, page windows and list printing.

use std::fmt::Write as _;

use clap::Args;
use serde_json::Value;

use super::{Col, DIM, Format, emit, paint, render_human, result, settings};

/// Paging flags of list commands that have no `--all` of their own.
#[derive(Args, Debug, Clone, Copy)]
pub struct PageArgs {
    /// Rows per page (`0`: every row).
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
    /// Page to show (1 is the first).
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
    pub page: u64,
}

/// Paging flags of list commands: `--limit`, `--page`, `--all`.
#[derive(Args, Debug, Clone, Copy)]
pub struct Paging {
    #[command(flatten)]
    pub p: PageArgs,
    /// Every row, on one page (same as `--limit 0`).
    #[arg(long, conflicts_with = "page")]
    pub all: bool,
}

/// A page request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// `None`: everything.
    pub limit: Option<usize>,
    /// 1-based.
    pub page: usize,
}

impl From<PageArgs> for Page {
    fn from(a: PageArgs) -> Self {
        Self { limit: (a.limit > 0).then_some(a.limit), page: usize::try_from(a.page).unwrap_or(1).max(1) }
    }
}

impl From<Paging> for Page {
    fn from(a: Paging) -> Self {
        if a.all { Self { limit: None, page: 1 } } else { a.p.into() }
    }
}

impl Page {
    /// Rows a server-side `limit` must return to cover this page.
    #[must_use]
    pub fn fetch(&self) -> Option<usize> {
        self.limit.map(|l| l * self.page)
    }

    /// Cuts `rows` (every row from the first up to at least the end of this
    /// page) to the page; returns the footer text for people.
    pub fn cut(&self, rows: &mut Vec<Value>, total: Total) -> Option<String> {
        let have = rows.len();

        let (count, more) = match total {
            Total::Rows => (have, false),
            Total::AtLeast => (have, true),
            Total::Known(n) => (n.max(have), false),
        };

        let Some(limit) = self.limit else {
            return (have > 0).then(|| format!("{have} rows"));
        };

        let start = limit * (self.page - 1);
        let end = (start + limit).min(have);
        let of = if more { format!("{count}+") } else { count.to_string() };

        if start >= have {
            rows.clear();
            return Some(format!("page {} is empty ({of} rows)", self.page));
        }

        rows.truncate(end);
        rows.drain(..start);
        let further = end < count || more;
        let next = if further { format!(" · next: --page {}", self.page + 1) } else { String::new() };
        let all = if further || self.page > 1 { " · every row: --all" } else { "" };

        Some(format!("showing {}–{end} of {of}{next}{all}", start + 1))
    }
}

/// How many rows a list has in all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Total {
    /// The rows given are all there are.
    Rows,
    /// The server stopped at the requested count: more may exist.
    AtLeast,
    /// The server said how many match.
    Known(usize),
}

/// Prints a list page: the table and, for people, a footer such as
/// `showing 1–50 of 312 · next: --page 2`. Machine formats get the page rows.
pub fn list(fmt: Format, rows: Vec<Value>, cols: Option<&[Col]>, page: Page, total: Total) {
    let mut rows = rows;
    let footer = page.cut(&mut rows, total);
    let value = Value::Array(rows);

    if fmt.is_machine() {
        result(fmt, &value, cols);
        return;
    }

    let empty = value.as_array().is_some_and(Vec::is_empty);
    let footer = footer.filter(|_| page.limit.is_some());

    // The footer already says the page is empty.
    let mut text = if empty && footer.is_some() { String::new() } else { render_human(&value, cols) };

    if let Some(f) = footer {
        let _ = writeln!(text, "{}", paint(settings().color_out, DIM, &f));
    }

    emit(&text);
}

/// [`list`] for an API answer that holds every row: the array itself, or
/// the array at `pointer` (`""`: the answer is the array).
pub fn list_value(fmt: Format, v: Value, pointer: &str, cols: Option<&[Col]>, page: impl Into<Page>) {
    let rows = if pointer.is_empty() { v } else { v.pointer(pointer).cloned().unwrap_or(Value::Null) };
    let rows = match rows {
        Value::Array(a) => a,
        _ => Vec::new(),
    };

    list(fmt, rows, cols, page.into(), Total::Rows);
}
