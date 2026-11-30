//! Per-user log signals (migration 0015).

use forge_core::log_signals::*;
use forge_core::logs::LogLevel;
use forge_core::model::User;
use forge_core::ports::UserRepository;
use forge_core::*;
use forge_store::Store;

async fn store() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();

    (s, dir)
}

async fn user(s: &Store, name: &str) -> UserId {
    let u = User {
        id: UserId::new(),
        username: Some(name.into()),
        email: None,
        display_name: name.into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    };
    s.create_user(&u).await.unwrap();

    u.id
}

fn signal(user: UserId, name: &str) -> LogSignal {
    LogSignal {
        id: LogSignalId::new(),
        user_id: user,
        name: name.into(),
        filter: LogSignalFilter {
            q: Some(r#"Worker="pm-rotation""#.into()),
            levels: vec![LogLevel::Warning],
            ..Default::default()
        },
        created_at: Timestamp(10),
        updated_at: Timestamp(10),
    }
}

#[tokio::test]
async fn signals_are_personal_named_once_and_capped() {
    let (s, _d) = store().await;
    let (alice, bob) = (user(&s, "alice").await, user(&s, "bob").await);

    let a = signal(alice, "Rotation worker");
    assert!(matches!(s.create_signal(&a, 2).await.unwrap(), SignalCreated::Created));
    assert_eq!(s.create_signal(&signal(alice, "Rotation worker"), 2).await.unwrap(), SignalCreated::NameTaken);
    assert!(
        matches!(s.create_signal(&signal(bob, "Rotation worker"), 2).await.unwrap(), SignalCreated::Created),
        "names are per user"
    );
    assert!(matches!(s.create_signal(&signal(alice, "Errors"), 2).await.unwrap(), SignalCreated::Created));
    assert_eq!(s.create_signal(&signal(alice, "Third"), 2).await.unwrap(), SignalCreated::Full);

    let list = s.list_signals(alice).await.unwrap();
    assert_eq!(list.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Errors", "Rotation worker"]);
    assert_eq!(list[1].filter, a.filter, "the filter round-trips");

    // Bob can't change or delete Alice's signal.
    let mut theirs = a.clone();
    theirs.user_id = bob;
    theirs.name = "hijack".into();
    assert!(!s.update_signal(&theirs).await.unwrap());
    assert!(!s.delete_signal(bob, a.id).await.unwrap());

    let mut renamed = a.clone();
    renamed.name = "Rotation".into();
    renamed.updated_at = Timestamp(20);
    assert!(s.update_signal(&renamed).await.unwrap());

    let mut clash = renamed.clone();
    clash.name = "Errors".into();
    assert!(matches!(s.update_signal(&clash).await, Err(DomainError::Conflict(_))), "a taken name is a conflict");

    assert!(s.delete_signal(alice, a.id).await.unwrap());
    assert_eq!(s.list_signals(alice).await.unwrap().len(), 1);
}
