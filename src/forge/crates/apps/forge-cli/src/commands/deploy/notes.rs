//! What Forge says to look at in a document: one warning line each.

use serde_json::Value;

use crate::Global;
use crate::out;

/// The notes of a validated document or a plan.
fn lines(v: &Value) -> Vec<String> {
    let notes = v["notes"].as_array().into_iter().flatten();

    notes.filter_map(Value::as_str).map(|n| format!("warning: {n}")).collect()
}

/// Prints them for people; a machine format has them in its document.
pub(super) fn warn(g: &Global, v: &Value) {
    if g.output.is_machine() {
        return;
    }

    for line in lines(v) {
        crate::errln!("{line}");
    }
}

/// A validated document, then its notes.
pub(super) fn validated(g: &Global, mut v: Value) {
    warn(g, &v);

    if let Some(o) = v.as_object_mut().filter(|_| !g.output.is_machine()) {
        o.remove("notes");
    }

    out::result(g.output, &v, None);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn notes_are_one_warning_each() {
        assert_eq!(lines(&json!({ "notes": ["port 80 is not published"] })), ["warning: port 80 is not published"]);
        assert!(lines(&json!({})).is_empty(), "an older server");
    }
}
