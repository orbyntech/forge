//! What a log search selects, from its query string and the caller's rights.

use std::collections::HashMap;

use forge_core::log_filter::{self, LogExpr, PlaceKind, ReaderClock};
use forge_core::logs::{LogCursor, LogLevel, LogPage, LogQuery, LogSource};
use forge_core::model::Service;
use forge_core::{Action, EntityKind, EntityRef, ServerId, ServiceId, Timestamp};
use forge_telemetry::log_export::LogFileFormat;
use forge_telemetry::log_places::{Places, ServicePlace};
use serde::Deserialize;

use super::{app_ref, logs_error};
use crate::api::areas::TelemetryArea;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// Default and largest page.
const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 500;
/// The furthest a clock is from UTC, minutes.
const MAX_UTC_OFFSET: i32 = 14 * 60;

/// Query string of the event list and the histogram.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LogsQuery {
    /// One service (kept for older links; same as `services=<id>`).
    #[schemars(with = "Option<String>")]
    pub service: Option<ServiceId>,
    /// Comma-separated service ids: every event of these services.
    pub services: Option<String>,
    /// Comma-separated `<service id>:<node id>` pairs: only events of that
    /// service that came from that node. OR'ed with `services`; with
    /// neither, every service the caller may read.
    pub instances: Option<String>,
    /// Comma-separated node ids: only events from these nodes.
    pub node: Option<String>,
    /// Container name, or a prefix of its id.
    pub container: Option<String>,
    /// Stack name (`<environment>/<stack>`, or a compose project).
    pub stack: Option<String>,
    /// `ingest` (sent by services), `container` (collected from Docker),
    /// `journal` (native services), `file` (listed log files), `syslog` or
    /// `gelf` (the node's receivers).
    pub source: Option<String>,
    /// Comma-separated level names; omitted: every level.
    pub levels: Option<String>,
    /// Search: words to find, and conditions such as
    /// `Customer = 'acme' AND StatusCode >= 500`, up to 4000 characters.
    pub q: Option<String>,
    /// Minutes the caller's clock is ahead of UTC, for dates in `q` without
    /// an offset (default 0).
    pub utc_offset: Option<i32>,
    /// Window start and end, epoch ms.
    pub from: Option<i64>,
    pub to: Option<i64>,
    /// Older than this cursor (the `next` of a previous page).
    pub before: Option<String>,
    /// Newer than this cursor (the `newest` of a previous page): live tail.
    pub after: Option<String>,
    /// Events per page, 1 to 500 (default 100); values of `logs/values`, 1 to
    /// 100 (default 10); events of `logs/export`, up to 100,000 (the default).
    pub limit: Option<u32>,
    /// `logs/values` only: the property or built-in name (`@Service`) to count.
    pub name: Option<String>,
    /// `logs/export` only: `csv` (the default) or `ndjson`.
    #[schemars(with = "Option<String>")]
    pub format: Option<LogFileFormat>,
}

impl LogsQuery {
    /// Whether the query names services or instances of them.
    pub(super) fn names_services(&self) -> bool {
        let given = |s: &Option<String>| s.as_deref().is_some_and(|s| s.contains(|c: char| c != ',' && c != ' '));

        self.service.is_some() || given(&self.services) || given(&self.instances)
    }
}

/// Most services or nodes one query may name.
const MAX_SELECTED: usize = 200;

fn id_list<T: std::str::FromStr>(s: Option<&str>, what: &'static str) -> ApiResult<Vec<T>> {
    let parts: Vec<&str> = s.unwrap_or_default().split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() > MAX_SELECTED {
        return Err(ApiError::bad_request(format!("`{what}` names at most {MAX_SELECTED} entries")));
    }

    parts
        .into_iter()
        .map(|p| p.parse().map_err(|_| ApiError::bad_request(format!("`{what}`: invalid id `{p}`"))))
        .collect()
}

fn instance_list(s: Option<&str>) -> ApiResult<Vec<(ServiceId, forge_core::ServerId)>> {
    let pairs: Vec<String> = id_list::<String>(s, "instances")?;
    pairs
        .iter()
        .map(|p| {
            let (a, n) =
                p.split_once(':').ok_or_else(|| ApiError::bad_request("`instances`: use `<service id>:<node id>`"))?;
            Ok((
                a.parse().map_err(|_| ApiError::bad_request(format!("`instances`: invalid service id `{a}`")))?,
                n.parse().map_err(|_| ApiError::bad_request(format!("`instances`: invalid node id `{n}`")))?,
            ))
        })
        .collect()
}

fn cursor(s: Option<&str>) -> ApiResult<Option<LogCursor>> {
    s.filter(|s| !s.is_empty())
        .map(|s| s.parse::<LogCursor>().map_err(|_| ApiError::bad_request("invalid cursor")))
        .transpose()
}

fn levels(s: Option<&str>) -> ApiResult<Vec<LogLevel>> {
    let mut out = Vec::new();

    for part in s.unwrap_or_default().split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let l = part.parse::<LogLevel>().map_err(ApiError::bad_request)?;
        if !out.contains(&l) {
            out.push(l);
        }
    }

    Ok(out)
}

/// The services the caller may read logs of.
async fn readable(
    state: &TelemetryArea,
    caller: &Caller,
    one: Option<ServiceId>,
) -> ApiResult<HashMap<ServiceId, Service>> {
    if let Some(id) = one {
        caller.authorize(Action::LogRead, app_ref(id)).await?;
    }

    let apps = state.logs.services(one).await.map_err(logs_error)?;
    if one.is_some() && apps.is_empty() {
        return Err(ApiError::not_found("service not found"));
    }

    let allowed = caller.can_many(Action::LogRead, apps.iter().map(|a| app_ref(a.id)).collect()).await;

    Ok(apps.into_iter().zip(allowed).filter(|(_, ok)| *ok).map(|(a, _)| (a.id, a)).collect())
}

/// The parsed search text, with the names of services, environments,
/// projects and nodes replaced by ids. Only `services`, which the caller may
/// read, can be named.
async fn search(
    state: &TelemetryArea,
    q: &LogsQuery,
    services: &HashMap<ServiceId, Service>,
) -> ApiResult<Option<LogExpr>> {
    let utc_offset_min = q.utc_offset.unwrap_or(0).clamp(-MAX_UTC_OFFSET, MAX_UTC_OFFSET);
    let clock = ReaderClock { now: state.clock.now(), utc_offset_min };
    let parsed = log_filter::parse(q.q.as_deref().unwrap_or_default(), clock);
    let Some(expr) = parsed.map_err(|e| ApiError::bad_request(e.to_string()))? else { return Ok(None) };
    let kinds = [PlaceKind::Service, PlaceKind::Environment, PlaceKind::Project, PlaceKind::Node];
    let named: Vec<PlaceKind> = kinds.into_iter().filter(|k| expr.names(*k)).collect();

    Ok(Some(places(state, services, &named).await?.resolve(expr)))
}

/// The names of `kinds`; services, environments and projects only of
/// `services`, which the caller may read.
pub(super) async fn places(
    state: &TelemetryArea,
    services: &HashMap<ServiceId, Service>,
    kinds: &[PlaceKind],
) -> ApiResult<Places> {
    let mut places = Places::default();

    if kinds.iter().any(|k| *k != PlaceKind::Node) {
        let names = state.environments.place_names(services.values()).await?;
        places.services = services
            .values()
            .map(|s| {
                let place = names.of(s.environment_id);

                ServicePlace {
                    id: s.id,
                    name: s.name.clone(),
                    environment: place.environment_name,
                    project: place.project_name,
                }
            })
            .collect();
    }

    if kinds.contains(&PlaceKind::Node) {
        let ids = state.logs.node_ids().await.map_err(logs_error)?;
        places.nodes = state.logs.node_names(&ids).await.into_iter().collect();
    }

    Ok(places)
}

/// Longest `container` or `stack` filter.
const MAX_FILTER: usize = 256;

fn text_filter(s: Option<&str>, what: &'static str) -> ApiResult<Option<String>> {
    let Some(v) = s.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    if v.len() > MAX_FILTER || v.chars().any(char::is_control) {
        return Err(ApiError::bad_request(format!("`{what}` is at most {MAX_FILTER} characters")));
    }

    Ok(Some(v.to_owned()))
}

fn source(s: Option<&str>) -> ApiResult<Option<LogSource>> {
    s.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            LogSource::parse(v).ok_or_else(|| {
                ApiError::bad_request("`source` is `ingest`, `container`, `journal`, `file`, `syslog` or `gelf`")
            })
        })
        .transpose()
}

/// The nodes whose unattributed container lines the caller may read
/// (`view` on the node), limited to `only` when it names any.
async fn open_nodes(state: &TelemetryArea, caller: &Caller, only: &[ServerId]) -> ApiResult<Vec<ServerId>> {
    let ids: Vec<ServerId> =
        if only.is_empty() { state.logs.node_ids().await.map_err(logs_error)? } else { only.to_vec() };
    let allowed =
        caller.can_many(Action::View, ids.iter().map(|id| EntityRef::new(EntityKind::Server, *id)).collect()).await;

    Ok(open_scope(true, ids, &allowed))
}

/// The nodes whose unattributed lines a query reads: none when the query
/// names services or instances (`everything` false), else each candidate
/// the caller may view (`allowed`, in the same order), sorted.
fn open_scope(everything: bool, candidates: Vec<ServerId>, allowed: &[bool]) -> Vec<ServerId> {
    if !everything {
        return Vec::new();
    }

    let mut out: Vec<ServerId> =
        candidates.into_iter().zip(allowed.iter()).filter(|(_, ok)| **ok).map(|(id, _)| id).collect();
    out.sort_unstable();
    out.dedup();

    out
}

pub(super) async fn build_query(
    state: &TelemetryArea,
    caller: &Caller,
    q: &LogsQuery,
) -> ApiResult<(LogQuery, HashMap<ServiceId, Service>)> {
    let mut whole: Vec<ServiceId> = id_list(q.services.as_deref(), "services")?;
    whole.extend(q.service);
    let instances = instance_list(q.instances.as_deref())?;

    // A single named service keeps the old behaviour (403 when not allowed).
    let one = match (whole.as_slice(), instances.is_empty()) {
        ([id], true) => Some(*id),
        _ => None,
    };

    let names = readable(state, caller, one).await?;

    // Every named service must be one the caller may read; the answer is the
    // same as for a service that does not exist.
    if whole.iter().chain(instances.iter().map(|(a, _)| a)).any(|a| !names.contains_key(a)) {
        return Err(ApiError::not_found("service not found"));
    }

    let filter = search(state, q, &names).await?;
    let before = cursor(q.before.as_deref())?;
    let after = cursor(q.after.as_deref())?;
    let page = match (before, after) {
        (Some(_), Some(_)) => return Err(ApiError::bad_request("use `before` or `after`, not both")),
        (b, None) => LogPage::Older(b),
        (None, Some(a)) => LogPage::Newer(a),
    };

    let nodes: Vec<ServerId> = id_list(q.node.as_deref(), "node")?;

    // Unattributed container lines join only a query that names no service.
    let everything = whole.is_empty() && instances.is_empty();
    let open = if everything { open_nodes(state, caller, &nodes).await? } else { Vec::new() };
    let mut services = if everything { names.keys().copied().collect() } else { whole };
    services.sort_unstable();
    services.dedup();
    let mut instances = instances;
    instances.sort_unstable();
    instances.dedup();

    Ok((
        LogQuery {
            services,
            instances,
            open_nodes: open,
            nodes,
            container: text_filter(q.container.as_deref(), "container")?,
            stack: text_filter(q.stack.as_deref(), "stack")?,
            source: source(q.source.as_deref())?,
            levels: levels(q.levels.as_deref())?,
            filter,
            from: q.from.map(Timestamp),
            to: q.to.map(Timestamp),
            page,
            limit: q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
            // Set by the analytics worker from the runtime settings.
            limits: forge_core::logs::SearchLimits::default(),
        },
        names,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unattributed_lines_need_view_on_their_node() {
        let (a, b, c) = (ServerId::new(), ServerId::new(), ServerId::new());
        let open = open_scope(true, vec![a, b, c, a], &[true, false, true, true]);
        assert!(open.contains(&a) && open.contains(&c), "viewable nodes");
        assert!(!open.contains(&b), "a node the caller may not view stays closed");
        assert_eq!(open.len(), 2);
        assert!(open_scope(false, vec![a], &[true]).is_empty(), "a query that names services reads no node");
        assert!(open_scope(true, vec![a, b], &[]).is_empty(), "no answer means no access");
    }

    #[test]
    fn filters_are_checked() {
        assert_eq!(source(Some("container")).unwrap_or_default(), Some(LogSource::Container));
        assert_eq!(source(Some("journal")).unwrap_or_default(), Some(LogSource::Journal));
        assert!(source(Some("bogus")).is_err());
        assert_eq!(text_filter(Some("  web-1 "), "container").unwrap_or_default().as_deref(), Some("web-1"));
        assert!(text_filter(Some(&"x".repeat(MAX_FILTER + 1)), "stack").is_err());
        assert!(id_list::<ServerId>(Some("nope"), "node").is_err());
    }
}
