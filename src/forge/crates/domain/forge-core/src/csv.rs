//! Fields of a CSV file (RFC 4180) that people open in a spreadsheet.

/// Starts a CSV file: without it Excel reads UTF-8 text as the system's own
/// encoding and breaks every umlaut.
pub const BYTE_ORDER_MARK: char = '\u{feff}';

/// A CSV field: quoted when it holds a comma, quote or line break, and with
/// a leading `'` when a spreadsheet would read it as a formula.
#[must_use]
pub fn csv_field(s: &str) -> String {
    let neutral = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_owned() };

    if neutral.contains([',', '"', '\n', '\r']) {
        return format!("\"{}\"", neutral.replace('"', "\"\""));
    }

    neutral
}
