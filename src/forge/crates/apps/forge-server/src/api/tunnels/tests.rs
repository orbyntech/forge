use forge_core::*;
use serde_json::{Value, json};

use super::*;

#[test]
fn target_specs_accept_ports_as_list_csv_or_star() {
    let p = |v: Value| serde_json::from_value::<TargetSpec>(v).map(|t| t.ports);
    assert_eq!(p(json!({"kind": "app", "ref": "site"})).unwrap(), None);
    assert_eq!(p(json!({"kind": "app", "ref": "site", "ports": [5341, 80, 80]})).unwrap(), Some(vec![80, 5341]));
    assert_eq!(p(json!({"kind": "stack", "ref": "seq-b/seq", "ports": "80, 5341"})).unwrap(), Some(vec![80, 5341]));
    assert_eq!(p(json!({"kind": "ssh", "ref": "lab-b", "ports": "*"})).unwrap(), Some(vec![]));
    assert!(p(json!({"kind": "raw", "ref": "lab-b", "ports": [0]})).is_err());
    assert!(p(json!({"kind": "raw", "ref": "lab-b", "ports": "x"})).is_err());
    assert!(p(json!({"kind": "vpn", "ref": "lab-b"})).is_err(), "unknown kind");
}

#[test]
fn never_expiring_times_are_null_in_json() {
    assert_eq!(expiry_json(NEVER_EXPIRES), Value::Null);
    assert_eq!(expiry_json(Timestamp(5)), json!(5));
}
