#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests: unwrap and expect are fine in test code (CLAUDE.md)"
)]

use std::sync::Arc;

use forge_core::model::SessionKind;
use forge_core::{ManualClock, Timestamp};
use forge_identity::session_activity::{SessionActivityLog, public_id};
use forge_identity::*;
use forge_secrets::crypto::sha256_hex;
use forge_secrets::{Envelope, LocalKeyProvider};
use forge_store::Store;

const PW: &str = "a long enough password";

#[test]
fn public_ids_are_short_stable_and_not_the_hash() {
    let hash = sha256_hex(b"token");
    let id = public_id(&hash);
    assert_eq!(id.len(), 24);
    assert_eq!(id, public_id(&hash));
    assert!(!hash.starts_with(&id), "the id must not reveal the stored hash");
    assert_ne!(id, public_id(&sha256_hex(b"other")));
}

#[tokio::test]
async fn sessions_are_listed_touched_and_revoked_by_public_id() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("s.db")).await.unwrap());
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000_000)));
    let envelope = Envelope::new(Arc::new(LocalKeyProvider::from_bytes(&[1; 32]).unwrap()));
    let svc = IdentityService::new(
        store.clone(),
        store.clone(),
        store.clone(),
        envelope,
        clock.clone(),
        IdentityConfig::default(),
    );
    let log = SessionActivityLog::new(store.clone(), clock.clone());

    let user = svc.create_local_user("alice@example.com", "Alice", PW).await.unwrap();
    let a = svc.create_web_session(user.id, false).await.unwrap();
    let b = svc.create_web_session(user.id, false).await.unwrap();
    let sa = svc.authenticate(&a.session_token, SessionKind::Web).await.unwrap().unwrap().session;
    let sb = svc.authenticate(&b.session_token, SessionKind::Web).await.unwrap().unwrap().session;

    // Touch records the first use; a second within the minute is skipped.
    log.touch(&sa, Some("Browser/1.0"), Some("192.0.2.10".into())).await;
    clock.advance(std::time::Duration::from_secs(5));
    log.touch(&sa, Some("Browser/2.0"), Some("192.0.2.11".into())).await;

    let list = log.list(user.id, Some(&sa.id_hash)).await.unwrap();
    assert_eq!(list.len(), 2);
    let mine = list.iter().find(|s| s.current).unwrap();
    assert_eq!(mine.id, public_id(&sa.id_hash));
    assert_eq!(mine.user_agent.as_deref(), Some("Browser/1.0"));
    assert_eq!(mine.ip.as_deref(), Some("192.0.2.10"));
    assert!(mine.last_seen.is_some());
    assert!(list.iter().all(|s| s.id != sa.id_hash && s.id != sb.id_hash));

    // Another user cannot sign out alice's session.
    let bob = svc.create_local_user("bob@example.com", "Bob", PW).await.unwrap();
    assert!(log.revoke(bob.id, &public_id(&sb.id_hash), None).await.unwrap().is_none());

    let gone = log.revoke(user.id, &public_id(&sb.id_hash), Some(&sa.id_hash)).await.unwrap().unwrap();
    assert!(!gone.view.current);
    assert!(svc.authenticate(&b.session_token, SessionKind::Web).await.unwrap().is_none());
    assert_eq!(log.list(user.id, None).await.unwrap().len(), 1);
}
