use super::{CheckRef, Duration, Instant, MAX_PER_APP, MIN_INTERVAL, Refusal, Runner};

fn check(app: &str, name: &str) -> CheckRef {
    CheckRef {
        environment: "uat".into(),
        app: app.into(),
        purpose: forge_catalog::health::Purpose::Readiness,
        check: name.into(),
        revision: 1,
    }
}

/// A second run of a check is turned away, turning it away neither
/// blocks nor frees the first run's place, and starts keep their
/// distance whoever asks.
#[test]
fn a_check_holds_its_place_and_its_pace() {
    let r = Runner::new(std::env::temp_dir());
    let key = || check("api", "one").key();
    let t0 = Instant::now();
    let first = r.enter(key(), t0).unwrap();
    assert_eq!(r.enter(key(), t0).err(), Some(Refusal::Busy));
    assert_eq!(r.enter(key(), t0).err(), Some(Refusal::Busy), "a refusal frees nothing");
    drop(first);
    assert_eq!(r.enter(key(), t0 + Duration::from_millis(100)).err(), Some(Refusal::Throttled));
    let again = r.enter(key(), t0 + MIN_INTERVAL).unwrap();

    // Another check is not held up by this one.
    assert!(r.enter(check("api", "two").key(), t0).is_ok());
    drop(again);

    // Places of checks nobody ran for a long time are forgotten.
    let later = t0 + Duration::from_secs(7200);
    let _new = r.enter(check("api", "three").key(), later).unwrap();
    assert_eq!(r.places.lock().unwrap().len(), 1);
}

/// One app cannot take every place on the node, and a check waits
/// a short while for a place before it is turned away.
#[tokio::test(start_paused = true)]
async fn an_app_has_its_own_limit_inside_the_nodes() {
    let r = Runner::new(std::env::temp_dir());
    let mut held = Vec::new();

    for i in 0..MAX_PER_APP {
        held.push(r.queue(&check("api", &format!("c{i}"))).await.unwrap());
    }

    // The app is full: another of its checks waits, then is turned away.
    let started = tokio::time::Instant::now();
    assert_eq!(r.queue(&check("api", "more")).await.err(), Some(Refusal::Throttled));
    assert!(started.elapsed() >= super::QUEUE_WAIT);

    // Another app still gets a place at once.
    let other = r.queue(&check("web", "c")).await.unwrap();

    // A place that frees up within the wait is taken.
    let more = check("api", "more");
    let (got, ()) = tokio::join!(r.queue(&more), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        held.pop();
    });
    assert!(got.is_ok());
    drop(other);
}
