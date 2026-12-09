//! Tests for the job helpers.

use serde_json::json;

use super::*;

#[test]
fn job_ids_from_lists_and_single_jobs() {
    assert_eq!(job_ids(&json!([{ "id": "a" }, { "id": "b" }])), ["a", "b"]);
    assert_eq!(job_ids(&json!({ "id": "c" })), ["c"]);
    assert!(job_ids(&json!(null)).is_empty());
}
