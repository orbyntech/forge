use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

use async_trait::async_trait;
use forge_core::datastore::{StoreArea, StoreTable};

use super::*;

const MIB: u64 = 1024 * 1024;

#[derive(Debug)]
struct At(AtomicI64);

impl Clock for At {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::Relaxed))
    }
}

/// A database with `old` entries to clear.
#[derive(Debug)]
struct Fake {
    engine: StoreEngine,
    size: u64,
    old: AtomicU64,
    reads: AtomicU32,
    before: AtomicI64,
}

#[async_trait]
impl DataStore for Fake {
    async fn facts(&self) -> DomainResult<StoreFacts> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let table = |name: &str, bytes| StoreTable { name: name.into(), rows: 2, bytes };

        Ok(StoreFacts {
            engine: self.engine,
            version: "1".into(),
            size_bytes: self.size,
            free_bytes: Some(MIB),
            wal_bytes: Some(0),
            rows_estimated: false,
            tables: vec![table("users", 10), table("job_steps", 20), table("jobs", 30), table("audit_log", 40)],
        })
    }

    async fn count_history(&self, _: StoreHistory, before: Timestamp) -> DomainResult<u64> {
        self.before.store(before.0, Ordering::Relaxed);

        Ok(self.old.load(Ordering::Relaxed))
    }

    async fn clear_history(&self, _: StoreHistory, _: Timestamp, limit: u32) -> DomainResult<u64> {
        let n = self.old.load(Ordering::Relaxed).min(u64::from(limit));
        self.old.fetch_sub(n, Ordering::Relaxed);

        Ok(n)
    }

    async fn compact(&self) -> DomainResult<()> {
        Ok(())
    }
}

struct Env {
    admin: DataStoreAdmin,
    store: Arc<Fake>,
    clock: Arc<At>,
}

fn env(engine: StoreEngine, size: u64, old: u64) -> Env {
    let store =
        Arc::new(Fake { engine, size, old: AtomicU64::new(old), reads: AtomicU32::new(0), before: AtomicI64::new(0) });
    let clock = Arc::new(At(AtomicI64::new(100 * DAY_MS)));
    let retention = Retention { activity_days: 14, notification_days: 30, health_days: 7, command_log_days: 180 };

    Env { admin: DataStoreAdmin::new(store.clone(), clock.clone(), retention), store, clock }
}

#[tokio::test]
async fn tables_are_grouped_and_evidence_offers_nothing_to_clear() {
    let e = env(StoreEngine::Sqlite, 10 * MIB, 0);
    let v = e.admin.view().await.unwrap();
    let areas: Vec<_> = v.areas.iter().map(|a| (a.area, a.bytes, a.clear_min_days)).collect();

    assert_eq!(
        areas,
        [(StoreArea::Jobs, 50, Some(7)), (StoreArea::AuditLog, 40, None), (StoreArea::Configuration, 10, None)]
    );
    assert_eq!(v.areas[0].tables[0].name, "jobs", "the largest first");
    assert!(v.can_compact);
}

#[tokio::test]
async fn figures_are_read_again_after_a_while_and_after_a_change() {
    let e = env(StoreEngine::Sqlite, 10 * MIB, 3);
    let reads = || e.store.reads.load(Ordering::Relaxed);
    e.admin.view().await.unwrap();
    e.admin.view().await.unwrap();
    assert_eq!(reads(), 1);

    e.clock.0.fetch_add(FRESH_MS, Ordering::Relaxed);
    e.admin.view().await.unwrap();
    assert_eq!(reads(), 2);

    e.admin.clear(StoreHistory::Jobs, 30).await.unwrap();
    e.admin.view().await.unwrap();
    assert_eq!(reads(), 3);
}

#[tokio::test]
async fn clearing_goes_in_batches_and_stops_at_a_limit() {
    let e = env(StoreEngine::Sqlite, 10 * MIB, 1200);
    let c = e.admin.clear(StoreHistory::Jobs, 30).await.unwrap();
    assert_eq!((c.removed, c.more), (1200, false));

    let most = u64::from(BATCH * MAX_BATCHES);
    let e = env(StoreEngine::Sqlite, 10 * MIB, most + 5);
    let c = e.admin.clear(StoreHistory::Jobs, 30).await.unwrap();
    assert_eq!((c.removed, c.more), (most, true));
}

#[tokio::test]
async fn recent_history_cannot_be_cleared() {
    let e = env(StoreEngine::Sqlite, 10 * MIB, 3);

    for days in [0, 6, MAX_DAYS + 1, u32::MAX] {
        assert!(
            matches!(e.admin.clear(StoreHistory::Jobs, days).await, Err(DataStoreError::Days { min: 7 })),
            "{days}"
        );
    }

    assert_eq!(e.admin.count(StoreHistory::Activity, 1).await.unwrap(), 3);
    assert_eq!(e.store.before.load(Ordering::Relaxed), 99 * DAY_MS);
}

#[tokio::test]
async fn one_change_at_a_time() {
    let e = env(StoreEngine::Sqlite, 10 * MIB, 3);
    let _other = e.admin.working.lock().await;

    assert!(matches!(e.admin.clear(StoreHistory::Jobs, 30).await, Err(DataStoreError::Busy)));
    assert!(matches!(e.admin.compact().await, Err(DataStoreError::Busy)));
}

#[tokio::test]
async fn only_a_small_sqlite_file_is_compacted_while_forge_runs() {
    let e = env(StoreEngine::Sqlite, MAX_COMPACT_BYTES + MIB, 0);
    assert!(e.admin.compact().await.is_ok(), "the free room does not count");

    let e = env(StoreEngine::Sqlite, MAX_COMPACT_BYTES + 2 * MIB, 0);
    let refused = e.admin.compact().await.unwrap_err().to_string();
    assert!(refused.contains("201 MiB") && refused.contains("at most 200 MiB"), "{refused}");
    assert!(!e.admin.view().await.unwrap().can_compact);

    let e = env(StoreEngine::Postgres, MIB, 0);
    assert!(matches!(e.admin.compact().await, Err(DataStoreError::NothingToCompact)));
}
