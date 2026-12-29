//! How often each value of a name occurs in a log search (D-348).

use std::sync::Arc;

use duckdb::Connection;
use forge_core::DomainResult;
use forge_core::log_filter::{CountedValue, MAX_COUNTED_CHARS, MAX_VALUES, ValueCounts, ValueSource};
use forge_core::logs::LogQuery;

use crate::Error;
use crate::catalog::Catalog;
use crate::filter::operand_sql;
use crate::params::Params;
use crate::parts::Family;
use crate::read::{LOG_COLUMNS, log_where, log_window, union};
use crate::store::{DuckDb, ReadKind, search_err, search_timeout};

impl DuckDb {
    pub(crate) async fn value_counts(
        &self,
        q: &LogQuery,
        sources: &[ValueSource],
        limit: u32,
    ) -> DomainResult<ValueCounts> {
        let (q2, sources) = (q.clone(), sources.to_vec());

        self.read(ReadKind::Search, search_timeout(q), move |cat, _, c| count(cat, c, &q2, &sources, limit))
            .await
            .map_err(search_err)
    }
}

/// The value as text; NULL when the event has none of `sources`.
fn value_sql(sources: &[ValueSource], p: &mut Params) -> String {
    let each: Vec<String> = sources
        .iter()
        .map(|s| match s {
            ValueSource::Text(operand) => operand_sql(operand, p),
            ValueSource::Level => "level".into(),
            ValueSource::ServiceId => "service_id".into(),
            ValueSource::NodeId => "server_id".into(),
        })
        .collect();

    format!("coalesce({}, NULL)", each.join(", "))
}

fn count(
    cat: &Arc<Catalog>,
    c: &Connection,
    q: &LogQuery,
    sources: &[ValueSource],
    limit: u32,
) -> Result<ValueCounts, Error> {
    if q.is_empty() || sources.is_empty() {
        return Ok(ValueCounts::default());
    }

    let (from, to) = log_window(q);
    let lease = cat.lease(&cat.overlapping(Family::Logs, from, to), false)?;
    let Some(src) = union(&lease, "app_logs", LOG_COLUMNS) else { return Ok(ValueCounts::default()) };

    let mut p = Params::default();
    let value = value_sql(sources, &mut p);
    let wh = log_where(q, &mut p);

    // The events without a value are the row that comes first.
    let rows = p.int(i64::from(limit.clamp(1, MAX_VALUES)) + 1);
    let sql = format!(
        "SELECT left(v, {}) AS value, n, sum(n) OVER ()::BIGINT AS total, count(v) OVER () AS different \
         FROM (SELECT {value} AS v, count(*) AS n FROM ({src}) WHERE {wh} GROUP BY v) \
         ORDER BY v IS NULL DESC, n DESC, v LIMIT {rows}",
        MAX_COUNTED_CHARS + 1
    );
    let mut st = c.prepare(&sql)?;
    let found = st.query_map(duckdb::params_from_iter(p.values()), |r| {
        Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
    })?;
    let number = |n: i64| u64::try_from(n).unwrap_or(0);
    let mut out = ValueCounts::default();

    for row in found {
        let (value, n, total, distinct) = row?;
        (out.events, out.distinct) = (number(total), number(distinct));

        match value {
            Some(value) => out.values.push(CountedValue { value, count: number(n) }),
            None => out.missing = number(n),
        }
    }

    out.events -= out.missing;
    out.values.truncate(limit as usize);

    Ok(out)
}
