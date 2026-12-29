//! The bound parameters of one read.

use duckdb::types::Value;

/// Bound parameters, `$1`, `$2`, ...
#[derive(Debug, Default)]
pub(crate) struct Params(Vec<Value>);

impl Params {
    fn push(&mut self, v: Value) -> String {
        self.0.push(v);
        format!("${}", self.0.len())
    }

    pub(crate) fn text(&mut self, s: impl Into<String>) -> String {
        self.push(Value::Text(s.into()))
    }

    pub(crate) fn int(&mut self, i: i64) -> String {
        self.push(Value::BigInt(i))
    }

    pub(crate) fn double(&mut self, n: f64) -> String {
        self.push(Value::Double(n))
    }

    pub(crate) fn values(&self) -> std::slice::Iter<'_, Value> {
        self.0.iter()
    }

    /// `col IN ($a, $b, ..)`, or `FALSE` for an empty list.
    pub(crate) fn in_list(&mut self, col: &str, items: impl IntoIterator<Item = String>) -> String {
        let ps: Vec<String> = items.into_iter().map(|s| self.text(s)).collect();
        if ps.is_empty() { "FALSE".into() } else { format!("{col} IN ({})", ps.join(", ")) }
    }
}
