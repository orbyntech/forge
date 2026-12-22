use forge_core::webhooks::{Signature, WebhookTarget};
use forge_core::{ServiceId, UserId};
use serde_json::json;

use super::WebhookBody;

#[test]
fn a_webhook_body_reads_missing_fields_as_defaults() {
    let id = ServiceId::new();
    let b: Option<WebhookBody> =
        serde_json::from_value(json!({ "name": "ci", "target": { "kind": "service", "id": id } })).ok();

    assert_eq!(
        b,
        Some(WebhookBody {
            name: "ci".into(),
            target: WebhookTarget::Service { id },
            signature: Signature::None,
            tag_pattern: None,
            enabled: true,
            run_as: None,
            create_service_account: false,
        })
    );
}

#[test]
fn run_as_is_a_user_id() {
    let id = ServiceId::new();
    let sa = UserId::new();
    let b: Option<WebhookBody> = serde_json::from_value(
        json!({ "name": "ci", "target": { "kind": "service", "id": id }, "run_as": sa.to_string() }),
    )
    .ok();

    assert_eq!(b.and_then(|b| b.run_as), Some(sa));
    assert!(
        serde_json::from_value::<WebhookBody>(
            json!({ "name": "ci", "target": { "kind": "service", "id": id }, "run_as": "svc-ci" })
        )
        .is_err()
    );
}
