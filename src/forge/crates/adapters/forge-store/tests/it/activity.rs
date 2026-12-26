//! The events of the Live events panel (migration 0026).

use forge_core::activity::*;
use forge_core::*;
use forge_store::Store;

fn event(id: &str, at: i64, background: bool) -> Activity {
    Activity {
        id: id.into(),
        at: Timestamp(at),
        category: ActivityCategory::Config,
        severity: ActivitySeverity::Info,
        title: id.into(),
        detail: None,
        background,
        service: None,
        stack: None,
        node: None,
        environment: Some(NamedRef::new("1", "staging")),
        actor: None,
        source: ActivitySource::Activity { count: None },
        visible_to: vec![EntityRef::platform()],
    }
}

#[tokio::test]
async fn events_are_replaced_by_id_paged_and_swept() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let ids = |page: Vec<Activity>| page.into_iter().map(|a| a.id).collect::<Vec<_>>();

    for a in [event("a", 1, false), event("b", 2, true), event("c", 3, false)] {
        s.put_activity(&a).await.unwrap();
    }

    // Read back whole, with who may see it.
    assert_eq!(s.get_activity("a").await.unwrap(), Some(event("a", 1, false)));
    assert!(!s.add_activity(&event("a", 9, false)).await.unwrap(), "stored already");

    assert_eq!(ids(s.recent_activity(None, false, 10).await.unwrap()), ["c", "a"]);
    assert_eq!(ids(s.recent_activity(None, true, 2).await.unwrap()), ["c", "b"]);
    assert_eq!(ids(s.recent_activity(Some(Timestamp(3)), true, 10).await.unwrap()), ["b", "a"]);

    // A later state takes the place of the earlier one.
    s.put_activity(&event("a", 4, false)).await.unwrap();
    assert_eq!(ids(s.recent_activity(None, false, 10).await.unwrap()), ["a", "c"]);

    // Background events go first.
    assert_eq!(s.sweep_activity(Timestamp(1), Timestamp(3)).await.unwrap(), 1);
    assert_eq!(s.sweep_activity(Timestamp(4), Timestamp(4)).await.unwrap(), 1);
    assert_eq!(ids(s.recent_activity(None, true, 10).await.unwrap()), ["a"]);
}
