use serde_json::json;

use super::*;

const SERVICE: &str = "0190b6a2-7c3e-7a10-8f00-00000000a001";

#[test]
fn purge_bodies_keep_their_wire_form() {
    assert_eq!(
        purge_body(Some(SERVICE.into()), Some(1_795_140_000_000), false).ok(),
        Some(json!({ "service_id": SERVICE, "before": 1_795_140_000_000_i64, "all": false }))
    );
    assert_eq!(purge_body(None, None, true).ok(), Some(json!({ "service_id": null, "before": null, "all": true })));
}

#[test]
fn log_key_bodies_keep_their_wire_form() {
    assert_eq!(log_key_body("api-prod".into()).ok(), Some(json!({ "name": "api-prod" })));
}

#[test]
fn the_export_file_names_its_format() {
    let format = |f: &str| export_format(std::path::Path::new(f)).ok();
    assert_eq!(format("errors.csv"), Some("csv"));
    assert_eq!(format("a/errors.NDJSON"), Some("ndjson"));
    assert_eq!(format("-"), Some("ndjson"));
    assert_eq!(format("errors.xlsx"), None);
    assert_eq!(format("errors"), None);
}
