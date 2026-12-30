//! The states nodes report for the instances of services.

use forge_core::ports::InstanceObservation;
use forge_core::{DomainResult, ServerId, ServiceId};

use crate::{Store, db_err};

/// Records what `server` reported, in one transaction; returns how many of
/// the instances exist.
pub(crate) async fn record<'a>(
    store: &Store,
    server: ServerId,
    observed: impl Iterator<Item = (ServiceId, &'a InstanceObservation)> + Send,
) -> DomainResult<u64> {
    let mut tx = store.pool().begin().await.map_err(db_err)?;
    let mut known = 0;

    for (service, seen) in observed {
        known += sqlx::query(
            "UPDATE service_instances SET state = $3, exit_code = $4, observed_at = $5
             WHERE service_id = $1 AND server_id = $2",
        )
        .bind(service.to_string())
        .bind(server.to_string())
        .bind(seen.state.clone())
        .bind(seen.exit_code)
        .bind(seen.at.0)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?
        .rows_affected();
    }

    tx.commit().await.map_err(db_err)?;

    Ok(known)
}
