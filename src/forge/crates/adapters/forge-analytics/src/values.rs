//! How often each value of a name occurs in a log search (D-348).

use forge_core::DomainResult;
use forge_core::log_filter::{CountedValue, MAX_COUNTED_CHARS, MAX_VALUES, ValueCounts, ValueSource};
use forge_core::logs::LogQuery;
use serde::Deserialize;

use crate::clickhouse::{ClickHouse, Query, log_where, search_settings};
use crate::filter::{FilterParams, operand_sql};

#[derive(Deserialize)]
struct Row {
    value: Option<String>,
    n: u64,
    total: u64,
    different: u64,
}

/// The value as text; NULL when the event has none of `sources`.
fn value_sql(sources: &[ValueSource], p: &mut FilterParams) -> String {
    let each: Vec<String> = sources
        .iter()
        .map(|s| match s {
            ValueSource::Text(operand) => operand_sql(operand, p),
            ValueSource::Level => "toString(level)".into(),
            ValueSource::ServiceId => "toString(service_id)".into(),
            ValueSource::NodeId => "toString(server_id)".into(),
        })
        .collect();

    format!("coalesce({}, NULL)", each.join(", "))
}

impl ClickHouse {
    pub(crate) async fn value_counts(
        &self,
        q: &LogQuery,
        sources: &[ValueSource],
        limit: u32,
    ) -> DomainResult<ValueCounts> {
        if q.is_empty() || sources.is_empty() {
            return Ok(ValueCounts::default());
        }

        let (wh, mut params) = log_where(q);
        let mut p = FilterParams::named("v");
        let value = value_sql(sources, &mut p);
        params.extend(p.into_inner());

        // The events without a value are the row that comes first.
        params.push(("rows".into(), (limit.clamp(1, MAX_VALUES) + 1).to_string()));
        let sql = format!(
            "SELECT leftUTF8(v, {}) AS value, n, sum(n) OVER () AS total, count(v) OVER () AS different
             FROM (SELECT {value} AS v, count() AS n FROM app_logs WHERE {wh} GROUP BY v)
             ORDER BY isNull(v) DESC, n DESC, v LIMIT {{rows:UInt32}}",
            MAX_COUNTED_CHARS + 1
        );
        let params: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let rows: Vec<Row> = self.rows_with(Query { sql, params }, &search_settings(q)).await?;
        let mut out = ValueCounts::default();

        for r in rows {
            (out.events, out.distinct) = (r.total, r.different);

            match r.value {
                Some(value) => out.values.push(CountedValue { value, count: r.n }),
                None => out.missing = r.n,
            }
        }

        out.events -= out.missing;
        out.values.truncate(limit as usize);

        Ok(out)
    }
}
