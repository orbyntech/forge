use serde_json::json;

use super::*;

fn entry(action: &str, outcome: AuditOutcome, details: Value) -> AuditEntry {
    AuditEntry {
        seq: 1,
        id: "1".into(),
        at: forge_core::Timestamp(1),
        actor: "user:1".into(),
        action: action.into(),
        resource: "service:1".into(),
        workspace_id: None,
        outcome,
        details,
        source_ip: None,
        prev_hash: String::new(),
        hash: String::new(),
        signature: String::new(),
    }
}

#[test]
fn only_listed_entries_appear_and_with_nothing_but_a_name() {
    let details = json!({ "service": "shop", "env": { "TOKEN": "secret" }, "tag": "secret" });
    let c = change(&entry("service.update", AuditOutcome::Success, details)).unwrap();
    assert_eq!(c.title(&Place::default()), "Service shop was changed");
    assert_eq!(c.detail, None);

    assert_eq!(change(&entry("auth.login", AuditOutcome::Success, json!({}))), None);
    assert_eq!(change(&entry("service.update", AuditOutcome::Denied, json!({}))), None);
    assert_eq!(change(&entry("service.update", AuditOutcome::Failure, json!({}))), None);
}

#[test]
fn a_failed_renewal_and_a_received_release_are_told() {
    let c = change(&entry("site.certificate.renew", AuditOutcome::Failure, json!({ "site": "shop" }))).unwrap();
    assert_eq!(
        (c.title(&Place::default()).as_str(), c.severity),
        ("Renewing the certificate of shop failed", Severity::Failure)
    );

    let c =
        change(&entry("webhook.deliver", AuditOutcome::Success, json!({ "service": "shop", "tag": "1.4" }))).unwrap();
    assert_eq!(c.title(&Place::default()), "Release received for shop");
    assert_eq!(c.detail.as_deref(), Some("tag 1.4"));
}

#[test]
fn an_id_is_not_a_name() {
    let id = forge_core::JobId::new().to_string();
    let c = change(&entry("service.create", AuditOutcome::Success, json!({ "service": id }))).unwrap();

    assert_eq!(c.title(&Place::default()), "Service was created");
}
