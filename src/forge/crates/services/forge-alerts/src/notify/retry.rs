//! Retrying a failed delivery by hand: a new delivery with the same message
//! intent, due at once. The failed one stays as the record of what happened.

use forge_core::notifications::{Delivery, DeliveryEvent, DeliveryStatus};
use forge_core::{DeliveryId, DomainError, DomainResult};

use super::Notifier;

/// The dedupe key of the retry of `failed`: one retry per failed delivery,
/// so a repeated request adds nothing.
#[must_use]
pub fn retry_key(failed: DeliveryId) -> String {
    format!("retry-of|{failed}")
}

impl Notifier {
    /// Queues a new delivery for the alarm event, policy and channel of the
    /// failed delivery `id`, due now; the dispatch loop sends it with the
    /// usual attempts. `NotFound` for an unknown id, `Invalid` for a test
    /// message (send a new test instead), `Conflict` when the delivery has
    /// not failed or was retried already. Returns the new delivery.
    pub async fn retry_delivery(&self, id: DeliveryId) -> DomainResult<Delivery> {
        let old = self.store.get_delivery(id).await?.ok_or_else(|| DomainError::NotFound("delivery".into()))?;

        if old.event == DeliveryEvent::Test {
            return Err(DomainError::Invalid("a test message is not retried: send a new test".into()));
        }

        if old.status != DeliveryStatus::Failed {
            return Err(DomainError::Conflict(format!(
                "only a failed delivery can be retried; this one is {}",
                old.status.as_str()
            )));
        }

        let now = self.clock.now();
        let retry = Delivery {
            id: DeliveryId::new(),
            dedupe_key: retry_key(id),
            status: DeliveryStatus::Pending,
            attempts: 0,
            next_attempt_at: now,
            lease_until: None,
            last_error: None,
            last_http_status: None,
            detail: None,
            silence_id: None,
            released_at: None,
            created_at: now,
            finished_at: None,
            ..old
        };

        if self.store.add_deliveries(std::slice::from_ref(&retry)).await? == 0 {
            return Err(DomainError::Conflict("this delivery was retried already".into()));
        }

        Ok(retry)
    }
}
