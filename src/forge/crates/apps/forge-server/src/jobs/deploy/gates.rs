//! What a readiness probe and a canary's traffic say about a rollout.

use forge_catalog::deploy as cat;
use serde_json::Value;

use crate::deploy::TrafficSample;

/// The failing checks of a probe answer, for people.
pub(super) fn failing_checks(out: &Value) -> String {
    let failing: Vec<String> = out["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["ok"] == false)
        .map(|c| {
            let detail = c["detail"].as_str().unwrap_or_default();
            if detail.is_empty() {
                c["name"].as_str().unwrap_or("?").to_owned()
            } else {
                format!("{}: {detail}", c["name"].as_str().unwrap_or("?"))
            }
        })
        .collect();
    if failing.is_empty() { "not ready".into() } else { failing.join("; ") }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Pass,
    TooLittle,
    Fail(String),
}

/// A canary's gates against the new release's traffic.
pub(super) fn judge(a: &cat::Analysis, s: &TrafficSample) -> Verdict {
    if s.requests < u64::from(a.min_requests) {
        return Verdict::TooLittle;
    }

    if let Some(max) = a.max_error_rate {
        let pct = s.errors * 100 / s.requests.max(1);
        if pct > u64::from(max) {
            return Verdict::Fail(format!("{pct}% of {} requests failed (at most {max}%)", s.requests));
        }
    }

    if let (Some(max), Some(p95)) = (a.max_p95_ms, s.p95_ms)
        && p95 > u64::from(max)
    {
        return Verdict::Fail(format!("p95 {p95} ms (at most {max} ms)"));
    }

    Verdict::Pass
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn canary_gates_judge_errors_latency_and_volume() {
        let a = cat::Analysis { max_error_rate: Some(1), max_p95_ms: Some(300), min_requests: 20 };
        let s = |requests, errors, p95| TrafficSample { requests, errors, p95_ms: p95 };
        assert_eq!(judge(&a, &s(10, 9, None)), Verdict::TooLittle);
        assert_eq!(judge(&a, &s(200, 2, Some(120))), Verdict::Pass, "1% is allowed");
        assert!(matches!(judge(&a, &s(200, 4, Some(120))), Verdict::Fail(m) if m.contains("2%")));
        assert!(matches!(judge(&a, &s(200, 0, Some(900))), Verdict::Fail(m) if m.contains("p95 900")));
    }

    #[test]
    fn probe_answers_name_the_failing_checks() {
        let out = json!({ "ready": false, "checks": [
            { "name": "default", "ok": true, "detail": "" },
            { "name": "http", "ok": false, "detail": "status 503" },
            { "name": "cmd", "ok": null, "detail": "checked by the node's health runner" },
        ] });
        assert_eq!(failing_checks(&out), "http: status 503");
        assert_eq!(failing_checks(&json!({ "ready": false })), "not ready");
    }
}
