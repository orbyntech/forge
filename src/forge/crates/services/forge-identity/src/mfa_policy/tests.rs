use std::sync::Arc;

use forge_core::model::User;
use forge_core::passkey::{Passkey, PasskeyRepository};
use forge_core::ports::{SettingsRepository, UserRepository};
use forge_core::{Timestamp, UserId};
use forge_store::Store;

use super::{MfaChange, MfaPolicy, MfaPolicyError, MfaPolicySource, SETTING_KEY};

fn user(totp: bool) -> User {
    let id = UserId::new();

    User {
        id,
        username: Some(format!("u-{id}")),
        email: None,
        display_name: "U".into(),
        password_hash: None,
        totp_secret_sealed: totp.then(|| "sealed".to_owned()),
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    }
}

async fn store(dir: &tempfile::TempDir) -> Arc<Store> {
    Arc::new(Store::open_sqlite(&dir.path().join("p.db")).await.unwrap_or_else(|e| panic!("{e}")))
}

async fn policy(s: &Arc<Store>, configured: bool) -> MfaPolicy {
    MfaPolicy::load(s.clone(), s.clone(), configured).await.unwrap_or_else(|e| panic!("{e}"))
}

#[tokio::test]
async fn the_setting_overrides_the_configured_value_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let s = store(&dir).await;
    let p = policy(&s, false).await;
    assert!(!p.required());
    assert_eq!(p.view().source, MfaPolicySource::Config);

    let admin = user(true);
    let v = p.set(&admin, true, Timestamp(2)).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(v.required && p.required(), "applies at once");
    assert_eq!((v.source, v.configured, v.setting), (MfaPolicySource::Setting, false, Some(true)));

    // A new start reads the stored value.
    assert!(policy(&s, false).await.required());

    // Clearing goes back to the configured value.
    assert_eq!(p.clear().await.unwrap_or_else(|e| panic!("{e}")), Some(true));
    assert!(!p.required());
    assert!(!policy(&s, false).await.required());
}

#[tokio::test]
async fn turning_it_on_needs_a_factor_of_your_own() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let s = store(&dir).await;
    let p = policy(&s, false).await;
    let none = user(false);
    s.create_user(&none).await.unwrap_or_else(|e| panic!("{e}"));

    let r = p.set(&none, true, Timestamp(2)).await;
    assert!(matches!(r, Err(MfaPolicyError::NoOwnFactor)), "{r:?}");
    assert!(!p.required(), "unchanged");
    assert_eq!(s.get_setting(SETTING_KEY).await.unwrap_or_else(|e| panic!("{e}")), None);

    // Turning it off never needs one.
    assert!(p.set(&none, false, Timestamp(2)).await.is_ok());

    // A passkey counts.
    let key = Passkey {
        id: "pk1".into(),
        user_id: none.id,
        credential_id: "cred".into(),
        public_key: "{}".into(),
        sign_count: 0,
        name: "key".into(),
        created_at: Timestamp(1),
        last_used_at: None,
    };
    s.add_passkey(&key).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(p.set(&none, true, Timestamp(3)).await.is_ok_and(|v| v.required));
}

#[tokio::test]
async fn a_stored_value_that_does_not_parse_is_ignored() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let s = store(&dir).await;
    s.put_setting(SETTING_KEY, "maybe", Timestamp(1)).await.unwrap_or_else(|e| panic!("{e}"));
    let p = policy(&s, true).await;
    assert!(p.required());
    assert_eq!(p.view().source, MfaPolicySource::Config);
}

#[test]
fn audit_details_name_the_change() {
    let on = MfaChange { from: false, to: true };
    assert_eq!(on.audit_details(None).to_string(), r#"{"from":false,"to":true}"#);
    assert_eq!(MfaChange { from: true, to: false }.audit_details(Some("cli"))["via"], "cli");
}
