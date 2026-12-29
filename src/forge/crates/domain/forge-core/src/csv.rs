//! Fields of a CSV file (RFC 4180) that people open in a spreadsheet.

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
