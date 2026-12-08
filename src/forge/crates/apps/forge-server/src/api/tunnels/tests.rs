use forge_core::*;
use serde_json::{Value, json};

use super::*;

#[test]
fn never_expiring_times_are_null_in_json() {
    assert_eq!(expiry_json(NEVER_EXPIRES), Value::Null);
    assert_eq!(expiry_json(Timestamp(5)), json!(5));
}
