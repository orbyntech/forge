use forge_core::analytics::{NodePoint, Resolution};
use serde_json::json;

use super::*;

fn point(t: i64, cpu: f32, used: u64, total: u64) -> NodePoint {
    NodePoint {
        t,
        cpu_avg: cpu,
        cpu_max: cpu,
        mem_used: used,
        mem_total: total,
        disk_used: 0,
        disk_total: 0,
        rx: 0,
        tx: 0,
        load1: 0.0,
    }
}

fn history(points: Vec<NodePoint>) -> NodeHistory {
    NodeHistory { server_id: ServerId::new(), from: 0, to: 0, resolution: Resolution::Minute, points }
}

#[test]
fn buckets_parse_and_never_exceed_the_point_cap() {
    let day = 86_400_000;
    assert_eq!(bucket_ms(Some("minute"), 0, 3_600_000), Ok(60_000));
    assert_eq!(bucket_ms(Some("hour"), 0, day), Ok(3_600_000));
    assert_eq!(bucket_ms(Some("300"), 0, 3_600_000), Ok(300_000));
    assert_eq!(bucket_ms(None, 0, 3_600_000), Ok(60_000));
    assert!(bucket_ms(Some("week"), 0, day).is_err());
    assert!(bucket_ms(Some("-5"), 0, day).is_err());

    // A week by the minute would be 10 080 points: widened to fit 500.
    let week = 7 * day;
    let b = bucket_ms(Some("minute"), 0, week).unwrap_or_default();
    assert!(week / b <= MAX_POINTS);
}

#[test]
fn nodes_are_averaged_per_bucket() {
    let a = history(vec![point(0, 10.0, 50, 100), point(60_000, 30.0, 25, 100)]);
    let b = history(vec![point(30_000, 20.0, 0, 0), point(600_000, 50.0, 75, 100)]);

    let out = average(&[a, b], 0, 600_000, 120_000);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0], FleetPoint { t: 0, cpu_pct: 20.0, mem_pct: 37.5 });
    assert_eq!(out[1], FleetPoint { t: 600_000, cpu_pct: 50.0, mem_pct: 75.0 });
}

#[test]
fn links_come_from_results_with_a_peer_id() {
    let (from, to) = (ServerId::new(), ServerId::new());
    let run = ProbeRun {
        t: 1_000,
        results: json!([
            { "server_id": to.to_string(), "reachable": true, "latency_ms": 1.25 },
            { "target": "192.0.2.9", "reachable": false },
        ]),
    };

    let out = links([(from, run)]);
    assert_eq!(out, vec![Link { from, to, ok: true, latency_ms: Some(1.25), checked_at: 1_000 }]);
}
