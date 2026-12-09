//! Printing results and errors as machine documents or human text.

use std::io::{IsTerminal, Write as _};

use serde_json::{Value, json};

use super::{Col, DIM, Format, SCHEMA, error_prefix, human_with, page, paint, settings, table_styled, to_xml, to_yaml};
use crate::error::CliError;

/// A machine document for `fmt`.
pub(super) fn document(fmt: Format, envelope: &Value) -> String {
    match fmt {
        Format::Json | Format::Table => {
            if std::io::stdout().is_terminal() {
                format!("{}\n", serde_json::to_string_pretty(envelope).unwrap_or_default())
            } else {
                format!("{envelope}\n")
            }
        }
        Format::Yaml => to_yaml(envelope),
        Format::Xml => to_xml(envelope),
    }
}

/// Prints human text, through the pager when it is longer than the screen.
pub fn emit(text: &str) {
    crate::history::capture::tee(text.as_bytes());
    let s = settings();
    let rows = crossterm::terminal::size().map(|(_, r)| usize::from(r)).unwrap_or(0);
    if s.pager && rows > 2 && text.lines().count() >= rows && page(text, rows) {
        return;
    }

    let _ = std::io::stdout().lock().write_all(text.as_bytes());
}

/// Prints a successful result.
pub fn result(fmt: Format, value: &Value, cols: Option<&[Col]>) {
    if fmt.is_machine() {
        let doc = document(fmt, &json!({ "schema": SCHEMA, "result": value }));
        crate::history::capture::tee(doc.as_bytes());
        let _ = std::io::stdout().lock().write_all(doc.as_bytes());

        return;
    }

    emit(&render_human(value, cols));
}

/// The human view of `value` (table with `cols`, else key/value).
#[must_use]
pub fn render_human(value: &Value, cols: Option<&[Col]>) -> String {
    let s = settings();

    match (value, cols) {
        // An empty list says so instead of printing a bare header.
        (Value::Array(rows), Some(_)) if rows.is_empty() => format!("{}\n", paint(s.color_out, DIM, "no rows")),
        (Value::Array(rows), Some(cols)) => table_styled(rows, cols, s.color_out, s.offset),
        // A single object with columns is a one-row table, like a list.
        (Value::Object(_), Some(cols)) => table_styled(std::slice::from_ref(value), cols, s.color_out, s.offset),
        (Value::String(st), _) => format!("{st}\n"),
        _ => human_with(value, s.color_out, s.offset),
    }
}

/// Prints an error (a document on stdout in machine formats, text on stderr otherwise).
pub fn error(fmt: Format, e: &CliError) {
    if fmt.is_machine() {
        let body = json!({
            "schema": SCHEMA,
            "error": {
                "code": e.code,
                "class": e.exit.code(),
                "message": e.message,
                "retryable": e.retryable,
                "request_id": e.request_id,
                "exit_code": e.exit as i32,
            }
        });
        let doc = document(fmt, &body);
        crate::history::capture::tee(doc.as_bytes());
        let _ = std::io::stdout().lock().write_all(doc.as_bytes());

        return;
    }

    crate::history::capture::tee(format!("error: {} [{}]\n", e.message, e.code).as_bytes());
    let _ = writeln!(std::io::stderr().lock(), "{} {} [{}]", error_prefix(), e.message, e.code);
}
