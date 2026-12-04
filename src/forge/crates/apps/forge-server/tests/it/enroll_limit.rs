//! `[security.rate_limit] enroll_per_minute` (D-213): enrollment attempts
//! per client address per minute, read from the config file only.

use forge_server::config::{DEFAULT_ENROLL_PER_MINUTE, MIN_ENROLL_PER_MINUTE, ServerConfig};
use reqwest::StatusCode;

use crate::common::*;

/// Posts `n` malformed enrollments from this address and returns the
/// statuses in order. The limit applies before the body is read.
async fn attempts(h: &Harness, n: u32) -> Vec<StatusCode> {
    let http = reqwest::Client::builder().danger_accept_invalid_certs(true).build().unwrap();
    let mut out = Vec::new();

    for _ in 0..n {
        let r = http.post(format!("{}/agent/v1/enroll", h.agent_url)).body("not a request").send().await.unwrap();
        out.push(r.status());
    }

    out
}

#[tokio::test]
async fn the_default_allows_twenty_enrollments_a_minute_per_address() {
    assert_eq!(DEFAULT_ENROLL_PER_MINUTE, 20);
    assert_eq!(ServerConfig::default().security.rate_limit.enroll_per_minute, 20);

    let h = start().await;
    let got = attempts(&h, 21).await;

    assert!(got[..20].iter().all(|s| *s == StatusCode::BAD_REQUEST), "{got:?}");
    assert_eq!(got[20], StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_config_file_without_the_key_keeps_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forge.toml");
    std::fs::write(&path, "[security.rate_limit]\nper_ip_per_minute = 600\n").unwrap();

    let cfg = ServerConfig::load(Some(&path)).unwrap();

    assert_eq!(cfg.security.rate_limit.enroll_per_minute, DEFAULT_ENROLL_PER_MINUTE);
}

#[tokio::test]
async fn a_raised_limit_is_honoured() {
    let h = start_with(|c| c.security.rate_limit.enroll_per_minute = 30).await;
    let got = attempts(&h, 31).await;

    assert!(got[..30].iter().all(|s| *s == StatusCode::BAD_REQUEST), "{got:?}");
    assert_eq!(got[30], StatusCode::TOO_MANY_REQUESTS);
}

#[test]
fn a_limit_below_the_floor_is_refused() {
    let mut cfg = ServerConfig::default();
    cfg.security.rate_limit.enroll_per_minute = MIN_ENROLL_PER_MINUTE - 1;

    let err = cfg.validate().unwrap_err().to_string();
    assert!(err.contains("enroll_per_minute"), "{err}");

    cfg.security.rate_limit.enroll_per_minute = MIN_ENROLL_PER_MINUTE;
    assert!(cfg.validate().is_ok());
}
