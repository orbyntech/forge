//! What a rule sees now: how many of its resources have current data, and
//! which have none (D-352).

use std::collections::HashMap;

use serde_json::Value;

use crate::Global;
use crate::api::{Api, now_ms};
use crate::error::Result;
use crate::out;
use crate::support::age::ago;
use crate::support::lookup::node_names;

/// Prints a rule. In the human view the coverage follows as sentences.
pub(super) async fn show_rule(g: &Global, api: &mut Api, mut v: Value) -> Result<()> {
    if g.output.is_machine() {
        out::result(g.output, &v, None);
        return Ok(());
    }

    let coverage = v.as_object_mut().and_then(|o| o.remove("coverage")).unwrap_or(Value::Null);
    out::result(g.output, &v, None);

    // Only a rule with something missing needs the names of nodes.
    let names = if coverage["missing"].as_array().is_some_and(|m| !m.is_empty()) {
        node_names(api).await
    } else {
        HashMap::new()
    };

    for line in lines(&coverage, &names, now_ms()) {
        crate::errln!("{line}");
    }

    Ok(())
}

/// The coverage in sentences; nothing for a rule about events or from an
/// older server.
fn lines(c: &Value, names: &HashMap<String, String>, now: i64) -> Vec<String> {
    let (Some(total), Some(reporting)) = (c["total"].as_u64(), c["reporting"].as_u64()) else { return Vec::new() };

    let Some(warning) = c["warning"].as_str() else {
        return vec![format!("Current data: all {total} report this.")];
    };

    let missing: Vec<&Value> = c["missing"].as_array().into_iter().flatten().collect();
    let mut out = vec![format!("warning: {warning}")];

    out.extend(missing.iter().map(|m| {
        let id = m["resource"]["id"].as_str().unwrap_or("?");
        let name = m["name"].as_str().unwrap_or(id);
        let node = m["server_id"].as_str().map(|s| names.get(s).map_or(s, String::as_str));
        let place = node.filter(|n| *n != name).map_or_else(String::new, |n| format!(" on {n}"));

        let why = match (m["reason"].as_str(), m["last_at"].as_i64()) {
            (Some("deleted"), _) => "no longer exists".to_owned(),
            (_, Some(at)) => format!("last reported {}", ago(at, now)),
            _ => "no data yet".to_owned(),
        };

        format!("  {name}{place}: {why}")
    }));

    // Rows are per node, so only resources without any row are unnamed.
    let named: std::collections::HashSet<&str> = missing.iter().filter_map(|m| m["resource"]["id"].as_str()).collect();
    let hidden = total.saturating_sub(reporting).saturating_sub(named.len() as u64);

    if hidden > 0 {
        out.push(format!("  and {hidden} more"));
    }

    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn missing_resources_are_named_with_their_node_and_age() {
        let names = HashMap::from([("n1".to_owned(), "lab-a".to_owned())]);
        let c = json!({
            "total": 24, "reporting": 20, "warning": "20 of 24 services report this now.",
            "missing": [
                { "resource": { "kind": "service", "id": "s1" }, "name": "shop", "server_id": "n1", "reason": "stale", "last_at": 0 },
                { "resource": { "kind": "service", "id": "s2" }, "name": "web", "reason": "no_data" },
                { "resource": { "kind": "service", "id": "s3" }, "name": "s3", "reason": "deleted" },
            ],
        });
        assert_eq!(
            lines(&c, &names, 7_200_000),
            [
                "warning: 20 of 24 services report this now.",
                "  shop on lab-a: last reported 2 h ago",
                "  web: no data yet",
                "  s3: no longer exists",
                "  and 1 more",
            ]
        );
    }

    #[test]
    fn full_and_unknown_coverage() {
        let full = json!({ "total": 3, "reporting": 3, "missing": [] });
        assert_eq!(lines(&full, &HashMap::new(), 0), ["Current data: all 3 report this."]);
        assert!(lines(&Value::Null, &HashMap::new(), 0).is_empty());
    }
}
