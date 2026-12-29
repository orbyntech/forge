//! The events whose properties the search box suggests: the newest ones, and
//! also some of the services that write too little to be among those.

use std::collections::{HashMap, HashSet};

use forge_core::ServiceId;
use forge_core::analytics::{AnalyticsError, AnalyticsReader};
use forge_core::logs::{LogEvent, LogPage, LogQuery};

/// Events read at a time.
const SAMPLE: u32 = 500;
/// Most reads: each one leaves out the services the earlier ones showed enough of.
const MAX_ROUNDS: usize = 4;
/// Events of one service that show which properties it has.
const ENOUGH: usize = 20;

/// The newest events `query` selects, then the newest without the services
/// already seen, so one busy service does not hide the names of the others.
/// Only the first read has to succeed: fewer suggestions are better than none.
pub async fn sample(analytics: &dyn AnalyticsReader, query: LogQuery) -> Result<Vec<LogEvent>, AnalyticsError> {
    let mut query = LogQuery { page: LogPage::Older(None), limit: SAMPLE, ..query };
    let mut out = analytics.query_logs(&query).await?;
    let mut read = out.len();
    let mut known: HashSet<_> = out.iter().map(|e| e.id).collect();

    for _ in 1..MAX_ROUNDS {
        // A page that is not full held everything there is.
        if read < SAMPLE as usize || !leave_out_seen(&mut query, &out) || query.is_empty() {
            break;
        }

        let more = match analytics.query_logs(&query).await {
            Ok(more) => more,
            Err(e) => {
                tracing::debug!(error = %e, "suggesting property names from fewer events");
                break;
            }
        };

        read = more.len();
        out.extend(more.into_iter().filter(|e| known.insert(e.id)));
    }

    Ok(out)
}

/// Takes the services with [`ENOUGH`] events in `seen` out of `query`, and
/// lines of no service, which had their turn; `false` when that changes nothing.
fn leave_out_seen(query: &mut LogQuery, seen: &[LogEvent]) -> bool {
    let mut counts: HashMap<ServiceId, usize> = HashMap::new();

    for id in seen.iter().filter_map(|e| e.service_id) {
        *counts.entry(id).or_default() += 1;
    }

    let wanted = |id: &ServiceId| counts.get(id).is_none_or(|n| *n < ENOUGH);
    let before = query.services.len() + query.instances.len() + query.open_nodes.len();
    query.services.retain(wanted);
    query.instances.retain(|(id, _)| wanted(id));
    query.open_nodes.clear();

    query.services.len() + query.instances.len() < before
}

#[cfg(test)]
mod tests;
