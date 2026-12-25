use std::sync::Arc;

use forge_core::model::User;
use forge_core::passkey::{Passkey, PasskeyRepository};
use forge_core::ports::{SettingsRepository, UserRepository};
use forge_core::{Timestamp, UserId};
use forge_store::Store;

use super::{Methods, MethodsError, MfaMethods, SETTING_KEY};

async fn store(dir: &tempfile::TempDir) -> Arc<Store> {
    Arc::new(Store::open_sqlite(&dir.path().join("m.db")).await.unwrap())
}

async fn load(s: &Arc<Store>) -> MfaMethods {
    MfaMethods::load(s.clone(), s.clone()).await.unwrap()
}

#[tokio::test]
async fn a_change_applies_at_once_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir).await;
    let m = load(&s).await;
    assert_eq!(m.get(), Methods { totp: true, passkey: true }, "both by default");

    let only_passkeys = Methods { totp: false, passkey: true };
    m.set(only_passkeys, Timestamp(1)).await.unwrap();
    assert_eq!(m.get(), only_passkeys);
    assert_eq!(load(&s).await.get(), only_passkeys);

    let none = m.set(Methods { totp: false, passkey: false }, Timestamp(2)).await;
    assert!(matches!(none, Err(MethodsError::NoneLeft)), "{none:?}");
    assert_eq!(m.get(), only_passkeys, "unchanged");

    s.put_setting(SETTING_KEY, "junk", Timestamp(3)).await.unwrap();
    assert_eq!(load(&s).await.get(), Methods::default());
}

#[tokio::test]
async fn with_codes_off_they_count_only_for_an_account_without_a_passkey() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir).await;
    let m = load(&s).await;
    let id = UserId::new();
    let user = User {
        id,
        username: Some("k".into()),
        email: None,
        display_name: "K".into(),
        password_hash: None,
        totp_secret_sealed: Some("sealed".into()),
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    };
    s.create_user(&user).await.unwrap();
    m.set(Methods { totp: false, passkey: true }, Timestamp(1)).await.unwrap();
    assert!(m.codes_count_for(id).await.unwrap(), "their only factor keeps working");

    let key = Passkey {
        id: "pk1".into(),
        user_id: id,
        credential_id: "cred".into(),
        public_key: "{}".into(),
        sign_count: 0,
        name: "key".into(),
        created_at: Timestamp(1),
        last_used_at: None,
    };
    s.add_passkey(&key).await.unwrap();
    assert!(!m.codes_count_for(id).await.unwrap());

    m.set(Methods::default(), Timestamp(2)).await.unwrap();
    assert!(m.codes_count_for(id).await.unwrap(), "codes are on again");
}
