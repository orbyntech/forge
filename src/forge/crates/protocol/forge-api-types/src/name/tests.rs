use serde_json::json;

use super::{DnsNameRequest, SuffixRequest};

#[test]
fn a_dns_label_keeps_its_wire_form() {
    let body = DnsNameRequest { label: "web-1".into() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "label": "web-1" })));
    assert_eq!(serde_json::from_value::<DnsNameRequest>(json!({ "label": "web-1" })).ok(), Some(body));
    assert!(serde_json::from_value::<DnsNameRequest>(json!({})).is_err());
}

#[test]
fn a_suffix_keeps_its_wire_form() {
    let body = SuffixRequest { suffix: String::new() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "suffix": "" })));
    assert_eq!(serde_json::from_value::<SuffixRequest>(json!({ "suffix": "" })).ok(), Some(body));
    assert!(serde_json::from_value::<SuffixRequest>(json!({ "suffix": "", "x": 1 })).is_err());
}
