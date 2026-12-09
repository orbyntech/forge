use forge_core::ServiceId;
use serde_json::json;

use super::{NewLogKey, PurgeInput};

const SERVICE: &str = "0190b6a2-7c3e-7a10-8f00-00000000a001";

#[test]
fn a_purge_sends_every_field() {
    let one = PurgeInput { service_id: SERVICE.parse::<ServiceId>().ok(), before: Some(1_795_140_000_000), all: false };

    assert_eq!(
        serde_json::to_value(&one).ok(),
        Some(json!({ "service_id": SERVICE, "before": 1_795_140_000_000_i64, "all": false }))
    );
    assert_eq!(
        serde_json::to_value(PurgeInput { all: true, ..PurgeInput::default() }).ok(),
        Some(json!({ "service_id": null, "before": null, "all": true }))
    );
}

#[test]
fn a_purge_reads_an_empty_body_and_refuses_unknown_fields() {
    assert_eq!(serde_json::from_value::<PurgeInput>(json!({})).ok(), Some(PurgeInput::default()));
    assert!(serde_json::from_value::<PurgeInput>(json!({ "service": SERVICE })).is_err());
}

#[test]
fn a_log_key_sends_its_name() {
    let key = NewLogKey { name: "api-prod".into() };

    assert_eq!(serde_json::to_value(&key).ok(), Some(json!({ "name": "api-prod" })));
    assert_eq!(serde_json::from_value::<NewLogKey>(json!({ "name": "api-prod" })).ok(), Some(key));
}
