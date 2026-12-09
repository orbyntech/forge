//! Aligned text tables for lists.

use serde_json::Value;

use super::{BOLD, RESET, is_scalar, is_status_key, paint, scalar, status_style};

/// A table column: header and a JSON pointer into each row.
pub type Col = (&'static str, &'static str);

pub(super) fn clip(s: &str, max: usize) -> String {
    let s = s.replace(['\n', '\r'], " ");
    if s.chars().count() <= max { s } else { format!("{}…", s.chars().take(max - 1).collect::<String>()) }
}

/// Renders rows as an aligned text table (plain text).
#[cfg(test)]
#[must_use]
pub fn table(rows: &[Value], cols: &[Col]) -> String {
    table_styled(rows, cols, false, None)
}

pub(super) fn table_styled<H: AsRef<str>, P: AsRef<str>>(
    rows: &[Value],
    cols: &[(H, P)],
    color: bool,
    offset: Option<time::UtcOffset>,
) -> String {
    let key_of = |p: &str| p.rsplit('/').next().unwrap_or_default().to_owned();
    let data: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            cols.iter()
                .map(|(_, p)| {
                    let p = p.as_ref();
                    clip(&scalar(&key_of(p), r.pointer(p).unwrap_or(&Value::Null), offset), 60)
                })
                .collect()
        })
        .collect();
    let widths: Vec<usize> = cols
        .iter()
        .enumerate()
        .map(|(i, (h, _))| data.iter().map(|r| r[i].chars().count()).chain([h.as_ref().len()]).max().unwrap_or(0))
        .collect();
    let mut out = String::new();
    let last = cols.len().saturating_sub(1);
    let header: Vec<String> = cols
        .iter()
        .zip(&widths)
        .enumerate()
        .map(|(i, ((h, _), w))| {
            let h = h.as_ref();
            let cell = if i == last { h.to_owned() } else { format!("{h:<w$}") };
            paint(color, BOLD, &cell)
        })
        .collect();
    out.push_str(header.join("  ").trim_end());
    out.push('\n');

    for r in &data {
        let cells: Vec<String> = r
            .iter()
            .zip(&widths)
            .enumerate()
            .map(|(i, (c, w))| {
                let padded = if i == last { c.clone() } else { format!("{c:<w$}") };
                let status_col = is_status_key(&key_of(cols[i].1.as_ref())) || is_status_key(cols[i].0.as_ref());
                match status_style(c).filter(|_| color && status_col) {
                    Some(st) => padded.replacen(c.as_str(), &format!("{st}{c}{RESET}"), 1),
                    None => padded,
                }
            })
            .collect();
        out.push_str(cells.join("  ").trim_end());
        out.push('\n');
    }

    out
}

/// Columns for a list without defined ones: the first row's scalar fields.
pub(super) fn auto_cols(rows: &[Value]) -> Vec<(String, String)> {
    let Some(Value::Object(first)) = rows.first() else { return Vec::new() };
    first
        .iter()
        .filter(|(_, v)| is_scalar(v) || v.as_array().is_some_and(|a| a.iter().all(is_scalar)))
        .take(8)
        .map(|(k, _)| (k.to_uppercase(), format!("/{k}")))
        .collect()
}
