//! The self-contained HTML history page: inline CSS and JS, light and dark,
//! search and filters, expandable entries. Entries are embedded as JSON and
//! rendered with `textContent`, so output can never become markup.

use serde::Serialize;

use crate::history::store::Entry;

const TEMPLATE: &str = include_str!("page.html");
const SLOT: &str = "__FORGE_DATA__";

#[derive(Serialize)]
struct PageData<'a> {
    entries: &'a [Entry],
    /// Live mode: the page polls `entries?from=<next>`.
    live: bool,
    next: usize,
    host: Option<&'a str>,
}

/// Renders the page for `entries` (oldest first). With `live`, the page
/// polls the local server for entries after the first `entries.len()`.
#[must_use]
pub fn render(entries: &[Entry], live: bool, host: Option<&str>) -> String {
    let data = PageData { entries, live, next: entries.len(), host };

    // Serialising plain structs cannot fail; an empty list is a safe fallback.
    let json = serde_json::to_string(&data).unwrap_or_else(|_| "{\"entries\":[]}".to_owned());

    TEMPLATE.replacen(SLOT, &script_safe(&json), 1)
}

/// Makes JSON safe inside a `<script>` element: no `</script>` or `<!--`.
#[must_use]
pub fn script_safe(json: &str) -> String {
    json.replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::store::tests::entry;

    #[test]
    fn renders_a_safe_self_contained_page() {
        let hostile = entry("e1", 1_000, 2, "</script><script>alert(1)</script> & <!--");
        let page = render(&[hostile, entry("e2", 2_000, 0, "ok")], false, Some("lab-a"));

        assert!(page.starts_with("<!doctype html>"));
        assert!(!page.contains(SLOT));
        assert!(!page.contains("<script>alert(1)"), "output cannot close the data script");
        assert_eq!(page.matches("</script>").count(), 2, "only the page's own scripts");
        assert!(page.contains("\"id\":\"e1\"") && page.contains("\"id\":\"e2\""));
        assert!(page.contains("prefers-color-scheme:dark"));
        assert!(!page.contains("src=\"http") && !page.contains("href=\"http"), "no external resources");
        assert!(page.contains("\"live\":false"));
        assert!(render(&[], true, None).contains("\"live\":true,\"next\":0"));
    }
}
