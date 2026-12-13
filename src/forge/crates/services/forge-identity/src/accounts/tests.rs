use std::collections::BTreeSet;

use forge_core::UserId;

use super::{AccountBlock, account_block};

#[test]
fn self_and_last_admin_are_blocked() {
    let (a, b, c) = (UserId::new(), UserId::new(), UserId::new());
    let one: BTreeSet<_> = [a].into();
    let two: BTreeSet<_> = [a, b].into();
    assert_eq!(account_block(a, a, &two), Some(AccountBlock::Yourself), "yourself");
    assert_eq!(account_block(b, a, &one), Some(AccountBlock::LastAdmin), "the last enabled admin");
    assert!(account_block(b, a, &two).is_none(), "one of two admins");
    assert!(account_block(a, c, &one).is_none(), "not an admin");
}
