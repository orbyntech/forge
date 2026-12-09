use forge_core::Timestamp;
use forge_core::model::PackageRelease;
use serde_json::json;

use super::parse_releases;
use super::rows::line_for;

#[test]
fn parses_endoflife_documents() {
    let doc = json!([
        {"cycle": "17", "releaseDate": "2024-09-26", "eol": "2029-11-08", "latest": "17.7",
         "latestReleaseDate": "2025-11-13", "lts": false},
        {"cycle": "22", "lts": "2024-10-29", "eol": "2027-04-30", "latest": "22.21.1", "support": "2025-10-21"},
        {"cycle": 8, "eol": true, "latest": "8.0.4"}
    ]);
    let r = parse_releases("x", &doc, Timestamp(1));
    assert_eq!(r.len(), 3);
    assert_eq!(r[0].latest, "17.7");
    assert!(!r[0].lts);
    assert!(r[1].lts);
    assert_eq!(r[1].support_until.as_deref(), Some("2025-10-21"));
    assert_eq!(r[2].line, "8");
    assert_eq!(r[2].eol.as_deref(), Some("true"));
}

fn rel(line: &str, latest: &str) -> PackageRelease {
    PackageRelease {
        product: "p".into(),
        line: line.into(),
        latest: latest.into(),
        lts: false,
        released_at: None,
        latest_at: None,
        eol: None,
        support_until: None,
        fetched_at: Timestamp(0),
    }
}

#[test]
fn matches_release_lines() {
    let rs = vec![rel("8.0", "8.0.2"), rel("7.4", "7.4.6"), rel("7.2", "7.2.11"), rel("17", "17.7")];
    assert_eq!(line_for(&rs, "distro", "5:7.2.4-1").unwrap().line, "7.2");
    assert_eq!(line_for(&rs, "17", "17.6-1").unwrap().line, "17");
    assert!(line_for(&rs, "distro", "6.0.1").is_none());
}
