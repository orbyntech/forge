use serde_json::json;

use super::{CreateNamed, CreateUser, UpdateUser};

#[test]
fn a_tenant_round_trips() {
    let t = CreateNamed { name: "acme".into() };

    assert_eq!(serde_json::to_value(&t).ok(), Some(json!({ "name": "acme" })));
    assert_eq!(serde_json::from_value::<CreateNamed>(json!({ "name": "acme" })).ok(), Some(t));
}

#[test]
fn a_new_user_sends_every_field() {
    let u = CreateUser {
        username: Some("bob".into()),
        email: None,
        display_name: String::new(),
        password: "pw-654321".into(),
    };

    assert_eq!(
        serde_json::to_value(&u).ok(),
        Some(json!({ "username": "bob", "email": null, "display_name": "", "password": "pw-654321" }))
    );
}

#[test]
fn a_new_user_needs_only_a_password() {
    let u = serde_json::from_value::<CreateUser>(json!({ "password": "pw-654321" })).ok();

    assert!(u.as_ref().is_some_and(|u| u.username.is_none() && u.email.is_none() && u.display_name.is_empty()));
    assert!(serde_json::from_value::<CreateUser>(json!({ "username": "bob" })).is_err());
}

#[test]
fn a_user_change_sends_only_what_was_given() {
    let body = UpdateUser { disabled: Some(true), ..UpdateUser::default() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "disabled": true })));
    assert_eq!(serde_json::from_value::<UpdateUser>(json!({})).ok(), Some(UpdateUser::default()));
}
