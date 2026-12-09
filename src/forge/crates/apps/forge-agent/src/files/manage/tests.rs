use std::collections::HashMap;

use super::resolve_id;

/// Found on the lab: `chown 10001:10001` for a container's data folder
/// was refused because no host account has that id.
#[test]
fn numeric_ids_need_no_host_account() {
    let users = HashMap::from([(0, "root".to_owned()), (1000, "ops".to_owned())]);

    assert_eq!(resolve_id(&users, "ops", "user").ok(), Some(1000));
    assert_eq!(resolve_id(&users, "10001", "user").ok(), Some(10001));
    assert!(resolve_id(&users, "nobody-here", "user").is_err());
}
