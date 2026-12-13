//! Retrying a failed delivery by hand.

use super::*;

#[tokio::test]
async fn a_failed_delivery_is_retried_once_as_a_new_delivery() {
    let e = env().await;
    let c = e.webhook("ops", false).await;
    e.policy(&[&c]).await;
    e.fire(Severity::Major).await;

    // The receiver refuses for good: the delivery fails at once.
    e.receiver.script(&[SendOutcome::Status(404)]);
    e.n.plan().await.unwrap();
    assert_eq!(e.n.dispatch().await.unwrap().failed, 1);
    let failed = e.only().await;
    assert_eq!(failed.status, DeliveryStatus::Failed);

    // The retry is a new delivery for the same message, due now.
    let retry = e.n.retry_delivery(failed.id).await.unwrap();
    assert_ne!(retry.id, failed.id);
    assert_eq!((retry.status, retry.attempts, retry.next_attempt_at), (DeliveryStatus::Pending, 0, e.now()));
    assert_eq!((retry.alarm_id, retry.channel_id, retry.event), (failed.alarm_id, failed.channel_id, failed.event));

    // A second request adds nothing.
    assert!(matches!(e.n.retry_delivery(failed.id).await, Err(DomainError::Conflict(_))));

    // The loop sends it; the failed one stays as it was.
    assert_eq!(e.n.dispatch().await.unwrap().sent, 1);
    let (sent, attempts) = e.n.delivery(retry.id).await.unwrap();
    assert_eq!((sent.status, attempts.len()), (DeliveryStatus::Sent, 1));
    assert_eq!(e.n.delivery(failed.id).await.unwrap().0.status, DeliveryStatus::Failed);
    assert_eq!(e.receiver.count(), 2);

    // A sent delivery is not retried.
    assert!(matches!(e.n.retry_delivery(retry.id).await, Err(DomainError::Conflict(_))));
}

#[tokio::test]
async fn unknown_and_test_deliveries_are_not_retried() {
    let e = env().await;
    assert!(matches!(e.n.retry_delivery(DeliveryId::new()).await, Err(DomainError::NotFound(_))));

    let c = e.webhook("ops", false).await;
    e.receiver.script(&[SendOutcome::Status(503)]);
    let (test, _) = e.n.test_channel(c.id).await.unwrap();
    assert_eq!(test.status, DeliveryStatus::Failed);
    assert!(matches!(e.n.retry_delivery(test.id).await, Err(DomainError::Invalid(_))));
}
