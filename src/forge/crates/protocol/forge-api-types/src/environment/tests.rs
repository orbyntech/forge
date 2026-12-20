use serde_json::json;

use super::{PromoteEnvironment, UpdateEnvironment};

#[test]
fn an_update_sends_only_what_was_given() {
    let body = UpdateEnvironment { protected: Some(false), ..UpdateEnvironment::default() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "protected": false })));
    assert_eq!(serde_json::from_value::<UpdateEnvironment>(json!({})).ok(), Some(UpdateEnvironment::default()));
}

#[test]
fn a_promotion_defaults_to_applying_without_pruning() {
    let from = forge_core::EnvironmentId::new();
    let body = serde_json::from_value::<PromoteEnvironment>(json!({ "from": from.to_string() })).ok();

    assert_eq!(body, Some(PromoteEnvironment { from, dry_run: false, prune: false }));
}
