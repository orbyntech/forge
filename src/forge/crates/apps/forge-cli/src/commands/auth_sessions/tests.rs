use serde_json::json;

use super::pick_session;
use crate::error::Exit;

#[test]
fn sessions_are_picked_by_id_or_unique_prefix() {
    let all = json!([{ "id": "a1b2c3", "current": true }, { "id": "a1ffee" }, { "id": "d4e5f6" }]);

    assert_eq!(pick_session(&all, "d4").ok().map(|s| s["id"].clone()), Some(json!("d4e5f6")));
    assert_eq!(pick_session(&all, "a1b2c3").ok().map(|s| s["id"].clone()), Some(json!("a1b2c3")));
    assert_eq!(pick_session(&all, "a1").map_err(|e| e.exit).err(), Some(Exit::Usage));
    assert_eq!(pick_session(&all, "zz").map_err(|e| e.exit).err(), Some(Exit::NotFound));
}
