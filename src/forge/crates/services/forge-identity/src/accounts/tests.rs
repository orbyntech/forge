use std::collections::{BTreeSet, HashMap, HashSet};

use forge_core::model::User;
use forge_core::{Timestamp, UserId};

use super::{AccountBlock, AccountKind, account_block, account_rows};

fn user(name: &str) -> User {
    User {
        id: UserId::new(),
        username: Some(name.into()),
        email: None,
        display_name: String::new(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(0),
    }
}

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

#[test]
fn service_accounts_are_marked_in_the_account_list() {
    let (ada, ci) = (user("ada"), user("ci-deploy"));
    let active: HashMap<_, _> = [(ci.id, Timestamp(42))].into();
    let services: HashSet<_> = [ci.id].into();

    let rows = account_rows(vec![ada.clone(), ci.clone()], &active, &services);
    let kinds: Vec<_> = rows.iter().map(|r| (r.user.id, r.kind, r.last_active)).collect();
    assert_eq!(kinds, [(ada.id, AccountKind::Person, None), (ci.id, AccountKind::Service, Some(Timestamp(42)))]);

    let json = serde_json::to_value(&rows[1]).unwrap();
    assert_eq!(json["kind"], "service", "the console reads `kind`: {json}");
    assert_eq!(json["username"], "ci-deploy", "the user fields stay flat");
}
