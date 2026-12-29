//! The most frequent values of one name in a log search (D-348).

use std::collections::BTreeMap;

use forge_core::analytics::{AnalyticsError, AnalyticsReader};
use forge_core::log_filter::{MAX_COUNTED_CHARS, MAX_VALUES, PlaceKind, ValueCounts, ValueField};
use forge_core::logs::LogQuery;
use serde::Serialize;

use crate::log_places::Places;

/// One value and the events that have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopValue {
    pub value: String,
    pub count: u64,
    /// The value is longer than what is shown here.
    pub cut: bool,
}

/// The most frequent values of a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopValues {
    pub name: String,
    /// Events that have a value.
    pub events: u64,
    /// Events the search selects that have none.
    pub missing: u64,
    /// Different values, those beyond the limit included.
    pub distinct: u64,
    /// Most frequent first.
    pub values: Vec<TopValue>,
}

/// Counts the values of `name` in the events `q` selects. Names of services,
/// environments, projects and nodes come from `places`, which holds only
/// what the caller may read.
pub async fn top_values(
    analytics: &dyn AnalyticsReader,
    places: &Places,
    q: &LogQuery,
    name: &str,
    limit: u32,
) -> Result<TopValues, AnalyticsError> {
    let field = ValueField::parse(name).map_err(|e| AnalyticsError::Invalid(e.to_string()))?;

    // Several ids may share a name, so all of them are counted first.
    let wanted = if field.place.is_some() { MAX_VALUES } else { limit };
    let counts = analytics.log_values(q, &field.sources, wanted).await?;

    let mut counts = match field.place {
        Some(kind) => named(counts, kind, places),
        None => counts,
    };

    counts.values.truncate(limit as usize);

    let values = counts
        .values
        .into_iter()
        .map(|v| TopValue {
            cut: v.value.chars().count() > MAX_COUNTED_CHARS,
            value: v.value.chars().take(MAX_COUNTED_CHARS).collect(),
            count: v.count,
        })
        .collect();

    Ok(TopValues {
        name: name.trim().to_owned(),
        events: counts.events,
        missing: counts.missing,
        distinct: counts.distinct,
        values,
    })
}

/// `counts` with ids replaced by names; ids with the same name become one
/// value, and an id without a name counts as missing.
fn named(counts: ValueCounts, kind: PlaceKind, places: &Places) -> ValueCounts {
    let mut by_name: BTreeMap<String, u64> = BTreeMap::new();
    let mut unnamed = 0;

    for v in counts.values {
        match places.name_of(kind, &v.value) {
            Some(name) => *by_name.entry(name).or_default() += v.count,
            None => unnamed += v.count,
        }
    }

    let distinct = by_name.len() as u64;
    let mut values: Vec<_> =
        by_name.into_iter().map(|(value, count)| forge_core::log_filter::CountedValue { value, count }).collect();
    values.sort_by_key(|v| std::cmp::Reverse(v.count));

    ValueCounts { events: counts.events - unnamed, missing: counts.missing + unnamed, distinct, values }
}

#[cfg(test)]
mod tests {
    use forge_core::log_filter::CountedValue;
    use forge_core::{ServerId, ServiceId};

    use super::*;
    use crate::log_places::ServicePlace;

    #[test]
    fn services_with_one_name_count_as_one() {
        let place = |environment: &str| ServicePlace {
            id: ServiceId::new(),
            name: "api".into(),
            environment: Some(environment.into()),
            project: None,
        };
        let places = Places { services: vec![place("staging"), place("production")], nodes: Vec::new() };
        let value = |value: String, count| CountedValue { value, count };
        let counts = ValueCounts {
            events: 9,
            missing: 1,
            distinct: 4,
            values: vec![
                value(places.services[0].id.to_string(), 4),
                value(places.services[1].id.to_string(), 2),
                value(ServerId::new().to_string(), 2),
                value("own text".into(), 1),
            ],
        };

        let service = named(counts.clone(), PlaceKind::Service, &places);
        assert_eq!(service.values, [value("api".into(), 6), value("own text".into(), 1)]);
        assert_eq!((service.events, service.missing, service.distinct), (7, 3, 2));

        let environment = named(counts.clone(), PlaceKind::Environment, &places);
        assert_eq!(environment.values[0], value("staging".into(), 4));

        let project = named(counts, PlaceKind::Project, &places);
        assert_eq!((project.events, project.missing), (1, 9), "no project has a name");
    }
}
