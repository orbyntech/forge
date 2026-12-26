//! When a step of a rollout ran, for `forge deploy status`.

use serde_json::Value;

use crate::history::duration;
use crate::out::local_datetime;

/// ` (2026-12-26 10:00:01 UTC, 12.4 s)` for step `i` of the deployment `v`.
/// Empty for a step not reached yet, and for deployments and servers older
/// than this record.
pub(super) fn step_time(v: &Value, i: usize) -> String {
    let step = &v["step_times"][i];
    let Some(from) = step["started_at"].as_i64() else { return String::new() };
    let at = local_datetime(from);

    // A step that did not finish ended with the rollout.
    let took = |to: i64| duration(u64::try_from(to - from).unwrap_or(0));

    match (step["finished_at"].as_i64(), v["finished_at"].as_i64()) {
        (Some(to), _) => format!(" ({at}, {})", took(to)),
        (None, Some(to)) => format!(" ({at}, not finished after {})", took(to)),
        (None, None) => format!(" ({at}, running)"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_step_shows_its_start_and_how_long_it_took() {
        let t = 1_798_279_200_000_i64;
        let mut v = json!({
            "finished_at": null,
            "step_times": [
                { "started_at": t, "finished_at": t + 12_400 },
                { "started_at": t + 12_400, "finished_at": null },
            ],
        });

        assert!(step_time(&v, 0).ends_with(", 12.4 s)"), "{}", step_time(&v, 0));
        assert!(step_time(&v, 1).ends_with(", running)"));
        assert_eq!(step_time(&v, 2), "", "not reached");

        v["finished_at"] = json!(t + 72_400);
        assert!(step_time(&v, 1).ends_with(", not finished after 1 min 0 s)"));
        assert_eq!(step_time(&json!({}), 0), "", "an older server");
    }
}
