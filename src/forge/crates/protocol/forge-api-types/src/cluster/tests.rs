use serde_json::json;

use super::UpdateCluster;

#[test]
fn a_region_can_be_set_cleared_or_left_alone() {
    let set = serde_json::from_value::<UpdateCluster>(json!({ "region": "eu-west" })).ok();
    let cleared = serde_json::from_value::<UpdateCluster>(json!({ "region": null })).ok();
    let unchanged = serde_json::from_value::<UpdateCluster>(json!({})).ok();

    assert_eq!(set, Some(UpdateCluster { region: Some(Some("eu-west".into())) }));
    assert_eq!(cleared, Some(UpdateCluster { region: Some(None) }));
    assert_eq!(unchanged, Some(UpdateCluster { region: None }));
}

#[test]
fn a_cleared_region_is_sent_as_null() {
    let body = UpdateCluster { region: Some(None) };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "region": null })));
}
