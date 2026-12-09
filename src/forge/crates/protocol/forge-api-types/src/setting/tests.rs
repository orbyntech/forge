use serde_json::json;

use super::SettingValue;

#[test]
fn a_setting_value_round_trips() {
    let v = SettingValue { value: "on".into() };

    assert_eq!(serde_json::to_value(&v).ok(), Some(json!({ "value": "on" })));
    assert_eq!(serde_json::from_value::<SettingValue>(json!({ "value": "on" })).ok(), Some(v));
    assert!(serde_json::from_value::<SettingValue>(json!({})).is_err());
}
