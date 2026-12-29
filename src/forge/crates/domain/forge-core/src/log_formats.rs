//! Ingestion formats besides Seq/CLEF: OpenTelemetry logs (OTLP/HTTP with
//! JSON encoding) and plain JSON lines (NDJSON). Both become the same
//! [`LogEvent`]s, with the same limits, as [`crate::logs::parse_batch`].

use serde_json::{Map, Value};

use crate::logs::{
    Base, ClefError, IngestContext, LogEvent, MAX_BATCH_EVENTS, Parts, finish, parse_rfc3339_ms, take_str,
};

/// The OTLP/HTTP logs path (JSON encoding), on the node listener and the server.
pub const OTLP_PATH: &str = "/v1/logs";
/// The JSON-lines path, on the node listener and the server.
pub const NDJSON_PATH: &str = "/api/ingest/ndjson";
/// The Seq ingestion path.
pub const SEQ_PATH: &str = "/api/events/raw";
/// The Loki push path (JSON form).
pub const LOKI_PATH: &str = "/loki/api/v1/push";

/// The body format an ingest path takes: Seq, OTLP, NDJSON, Loki, or an
/// Elasticsearch `_bulk` path (`/_bulk`, `/<index>/_bulk`). `None` otherwise.
#[must_use]
pub fn format_of(path: &str) -> Option<crate::spool::BodyFormat> {
    use crate::spool::BodyFormat;

    match path {
        SEQ_PATH => Some(BodyFormat::Raw),
        OTLP_PATH => Some(BodyFormat::OtlpJson),
        NDJSON_PATH => Some(BodyFormat::Ndjson),
        LOKI_PATH => Some(BodyFormat::LokiJson),
        p if p == "/_bulk" || is_index_bulk(p) => Some(BodyFormat::EsBulk),
        _ => None,
    }
}

/// `/<index>/_bulk` with a plain index name.
fn is_index_bulk(p: &str) -> bool {
    p.strip_prefix('/').and_then(|r| r.strip_suffix("/_bulk")).is_some_and(|i| {
        !i.is_empty() && i.len() <= 255 && i.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    })
}

/// Elasticsearch's answer to a `_bulk` body Forge accepted: one `201` item
/// per `index`/`create` action (what Fluent Bit, Vector and Logstash check),
/// `delete` and `update` answered `200` as no-ops.
#[must_use]
pub fn es_bulk_reply(body: &str) -> String {
    let mut items = Vec::new();
    let mut lines = body.lines().filter(|l| !l.trim().is_empty());

    while let Some(line) = lines.next() {
        let Ok(Value::Object(action)) = serde_json::from_str::<Value>(line) else { continue };
        let Some(op) = action.keys().next().cloned() else { continue };

        if op != "delete" {
            lines.next();
        }

        let status = if matches!(op.as_str(), "index" | "create") { 201 } else { 200 };
        items.push(serde_json::json!({ op: { "status": status } }));
    }

    serde_json::json!({ "took": 0, "errors": false, "items": items }).to_string()
}

/// The ingest key of a request, looked up with `header` (a lower-case
/// header name to its value): `X-Seq-ApiKey`, `X-Forge-Log-Key`, or
/// `Authorization: Bearer <key>` (what OpenTelemetry exporters send).
pub fn ingest_key<'a>(header: impl Fn(&str) -> Option<&'a str>) -> Option<&'a str> {
    let get = |n: &str| header(n).map(str::trim).filter(|v| !v.is_empty());

    get("x-seq-apikey").or_else(|| get("x-forge-log-key")).or_else(|| {
        get("authorization")
            .and_then(|a| a.strip_prefix("Bearer ").or_else(|| a.strip_prefix("bearer ")))
            .map(str::trim)
    })
}

/// OTel semantic-convention attributes that carry an exception.
const EXCEPTION_KEYS: [&str; 3] = ["exception.type", "exception.message", "exception.stacktrace"];

/// The level name for an OTLP `SeverityNumber` (1–24, in groups of four).
#[must_use]
pub fn otlp_severity(n: i64) -> Option<&'static str> {
    Some(match n {
        1..=4 => "verbose",
        5..=8 => "debug",
        9..=12 => "information",
        13..=16 => "warning",
        17..=20 => "error",
        21..=24 => "fatal",
        _ => return None,
    })
}

/// An OTLP `AnyValue` (`{"stringValue": …}`, `{"kvlistValue": …}`, …) as
/// plain JSON. Integers arrive as strings in OTLP/JSON; they stay numbers
/// when they fit.
#[must_use]
pub fn any_value(v: &Value) -> Value {
    let Some(o) = v.as_object() else { return v.clone() };

    if let Some(s) = o.get("stringValue") {
        return s.clone();
    }

    if let Some(b) = o.get("boolValue") {
        return b.clone();
    }

    if let Some(i) = o.get("intValue") {
        return match i {
            Value::String(s) => s.parse::<i64>().map_or_else(|_| i.clone(), Value::from),
            other => other.clone(),
        };
    }

    if let Some(d) = o.get("doubleValue") {
        return d.clone();
    }

    if let Some(b) = o.get("bytesValue") {
        return b.clone();
    }

    if let Some(a) = o.get("arrayValue") {
        let items = a.get("values").and_then(Value::as_array).map(|vs| vs.iter().map(any_value).collect());

        return Value::Array(items.unwrap_or_default());
    }

    if let Some(kv) = o.get("kvlistValue") {
        return Value::Object(attributes(kv.get("values")));
    }

    Value::Null
}

/// OTLP `KeyValue` list (`[{"key": …, "value": AnyValue}]`) as an object.
fn attributes(list: Option<&Value>) -> Map<String, Value> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|kv| Some((kv.get("key")?.as_str()?.to_owned(), any_value(kv.get("value")?))))
        .collect()
}

/// Nanoseconds since the epoch, as OTLP/JSON writes them (a string or a
/// number), in milliseconds. `None` for 0 or anything unreadable.
fn nanos_ms(v: Option<&Value>) -> Option<i64> {
    let n: u128 = match v? {
        Value::String(s) => s.parse().ok()?,
        Value::Number(n) => u128::from(n.as_u64()?),
        _ => return None,
    };

    i64::try_from(n / 1_000_000).ok().filter(|ms| *ms > 0)
}

/// A trace or span id: lower-case hex, empty (all zero) ids dropped.
fn hex_id(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.to_ascii_lowercase();

    (!s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit()) && s.chars().any(|c| c != '0')).then_some(s)
}

/// Parses an OTLP/HTTP logs request in JSON encoding
/// (`ExportLogsServiceRequest`): every `resourceLogs[].scopeLogs[].logRecords[]`
/// becomes an event. The resource's and the record's attributes become
/// properties (the record's win); `exception.*` attributes become the
/// exception; the scope name is kept as `otel.scope`.
///
/// # Errors
/// A body that is not such a document, or more than [`MAX_BATCH_EVENTS`] records.
pub fn parse_otlp_json(body: &str, cx: IngestContext) -> Result<Vec<LogEvent>, ClefError> {
    let doc: Value = serde_json::from_str(body).map_err(|_| ClefError::NotAnObject(1))?;
    let resources = doc.get("resourceLogs").and_then(Value::as_array).ok_or(ClefError::NotAnObject(1))?;
    let mut out = Vec::new();

    for rl in resources {
        let resource = attributes(rl.pointer("/resource/attributes"));

        for sl in rl.get("scopeLogs").and_then(Value::as_array).into_iter().flatten() {
            let scope = sl.pointer("/scope/name").and_then(Value::as_str).filter(|s| !s.is_empty());

            for rec in sl.get("logRecords").and_then(Value::as_array).into_iter().flatten() {
                if out.len() >= MAX_BATCH_EVENTS {
                    return Err(ClefError::TooManyEvents(MAX_BATCH_EVENTS));
                }

                out.push(otlp_record(rec, &resource, scope, cx));
            }
        }
    }

    Ok(out)
}

fn otlp_record(rec: &Value, resource: &Map<String, Value>, scope: Option<&str>, cx: IngestContext) -> LogEvent {
    let mut props = resource.clone();
    props.extend(attributes(rec.get("attributes")));

    if let Some(s) = scope {
        props.insert("otel.scope".into(), Value::String(s.to_owned()));
    }

    let exception = exception_text(&mut props);
    let text = rec.get("severityText").and_then(Value::as_str);
    let number = rec.get("severityNumber").and_then(Value::as_i64).and_then(otlp_severity);
    let level = number.or(text).map(str::to_owned);

    // The number says how severe it is, the text what the service calls it.
    if let Some(text) = text {
        crate::log_level::keep_name(text, &mut props);
    }

    let message = match rec.get("body").map(any_value) {
        Some(Value::String(s)) => s,
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };

    let ts = nanos_ms(rec.get("timeUnixNano")).or_else(|| nanos_ms(rec.get("observedTimeUnixNano")));

    finish(
        Base::from(cx),
        Parts {
            ts,
            level,
            template: None,
            message: Some(message),
            exception,
            event_id: None,
            trace_id: hex_id(rec.get("traceId")),
            span_id: hex_id(rec.get("spanId")),
            props,
        },
    )
}

/// Takes the `exception.*` attributes out of `props` as one text:
/// `type: message`, then the stack trace.
fn exception_text(props: &mut Map<String, Value>) -> Option<String> {
    let [ty, msg, stack] = EXCEPTION_KEYS.map(|k| take_str(props, k).filter(|s| !s.is_empty()));
    let head = match (ty, msg) {
        (Some(t), Some(m)) => Some(format!("{t}: {m}")),
        (t, m) => t.or(m),
    };

    match (head, stack) {
        (Some(h), Some(s)) if s.contains(&h) => Some(s),
        (Some(h), Some(s)) => Some(format!("{h}\n{s}")),
        (h, s) => h.or(s),
    }
}

/// Keys that carry the time, level, message and exception in JSON lines,
/// in order of preference.
const TIME_KEYS: [&str; 5] = ["ts", "time", "timestamp", "@timestamp", "t"];
const LEVEL_KEYS: [&str; 5] = ["level", "lvl", "severity", "loglevel", "log.level"];
const MESSAGE_KEYS: [&str; 3] = ["msg", "message", "text"];
const ERROR_KEYS: [&str; 6] = ["exception", "error", "err", "stack", "error.stack_trace", "error.message"];

/// Parses JSON lines (`{"ts": …, "level": …, "msg": …, …}` per line), the
/// shape most structured loggers (pino, slog, zap, structlog) write. The time
/// is RFC 3339 or epoch milliseconds/seconds; the other fields become
/// properties.
///
/// # Errors
/// A line that is not a JSON object, or more than [`MAX_BATCH_EVENTS`] lines.
pub fn parse_ndjson(body: &str, cx: IngestContext) -> Result<Vec<LogEvent>, ClefError> {
    let mut out = Vec::new();

    for (n, line) in body.lines().enumerate() {
        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        if out.len() >= MAX_BATCH_EVENTS {
            return Err(ClefError::TooManyEvents(MAX_BATCH_EVENTS));
        }

        let Ok(Value::Object(o)) = serde_json::from_str::<Value>(line) else {
            return Err(ClefError::NotAnObject(n + 1));
        };

        out.push(json_event(o, cx));
    }

    Ok(out)
}

/// One structured JSON object as an event: the time, level, message,
/// exception and trace keys above are read; the rest stay properties.
fn json_event(mut o: Map<String, Value>, cx: IngestContext) -> LogEvent {
    let ts = TIME_KEYS.iter().find_map(|k| o.remove(*k)).and_then(|v| json_time(&v));
    let level = LEVEL_KEYS.iter().find_map(|k| level_of(o.remove(*k)));
    let message = MESSAGE_KEYS.iter().find_map(|k| take_str(&mut o, k));
    let exception = ERROR_KEYS.iter().find_map(|k| take_str(&mut o, k));
    let trace_id = ["trace_id", "traceId", "trace.id"].iter().find_map(|k| take_str(&mut o, k));
    let span_id = ["span_id", "spanId", "span.id"].iter().find_map(|k| take_str(&mut o, k));

    finish(
        Base::from(cx),
        Parts { ts, level, template: None, message, exception, event_id: None, trace_id, span_id, props: o },
    )
}

/// Labels that carry the level in a Loki stream.
const LOKI_LEVEL_LABELS: [&str; 3] = ["level", "detected_level", "severity"];

/// Parses a Loki push request in JSON form
/// (`{"streams":[{"stream":{labels},"values":[["<ns>","line",{meta}?]]}]}`).
/// Each value is one event: the line is read like container output (time
/// and level prefixes, logfmt), the stream's labels and the structured
/// metadata become properties, and a `level` label gives the level.
///
/// # Errors
/// A body that is not such a document, or more than [`MAX_BATCH_EVENTS`] lines.
pub fn parse_loki_json(body: &str, cx: IngestContext) -> Result<Vec<LogEvent>, ClefError> {
    let doc: Value = serde_json::from_str(body).map_err(|_| ClefError::NotAnObject(1))?;
    let streams = doc.get("streams").and_then(Value::as_array).ok_or(ClefError::NotAnObject(1))?;
    let mut out = Vec::new();

    for st in streams {
        let labels: Map<String, Value> = st.get("stream").and_then(Value::as_object).cloned().unwrap_or_default();
        let label_level = LOKI_LEVEL_LABELS.iter().find_map(|k| labels.get(*k)?.as_str().map(str::to_owned));

        for v in st.get("values").and_then(Value::as_array).into_iter().flatten() {
            if out.len() >= MAX_BATCH_EVENTS {
                return Err(ClefError::TooManyEvents(MAX_BATCH_EVENTS));
            }

            let Some(line) = v.get(1).and_then(Value::as_str) else { continue };
            let (level, message, mut props) = crate::logs::plain_line(line);
            props.extend(labels.clone());

            if let Some(Value::Object(meta)) = v.get(2) {
                props.extend(meta.clone());
            }

            out.push(finish(
                Base::from(cx),
                Parts {
                    ts: nanos_ms(v.get(0)),
                    level: label_level.clone().or_else(|| level.map(|l| l.as_str().to_owned())),
                    template: None,
                    message: Some(message),
                    exception: None,
                    event_id: None,
                    trace_id: None,
                    span_id: None,
                    props,
                },
            ));
        }
    }

    Ok(out)
}

/// Parses an Elasticsearch `_bulk` body: action lines (`index`, `create`)
/// each followed by a document, read like a JSON line (ECS fields such as
/// `@timestamp`, `log.level`, `message` and `error.stack_trace`). `delete`
/// and `update` actions are skipped; the index name is kept as `es.index`.
/// Returns the events and the number of actions, for the reply.
///
/// # Errors
/// A line that is not a JSON object, or more than [`MAX_BATCH_EVENTS`] documents.
pub fn parse_es_bulk(body: &str, cx: IngestContext) -> Result<Vec<LogEvent>, ClefError> {
    let mut out = Vec::new();
    let mut lines = body.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());

    while let Some((n, action)) = lines.next() {
        let Ok(Value::Object(action)) = serde_json::from_str::<Value>(action) else {
            return Err(ClefError::NotAnObject(n + 1));
        };

        let Some((op, meta)) = action.into_iter().next() else { continue };

        // `delete` has no document; `update` carries a partial one Forge can't apply.
        if op == "delete" {
            continue;
        }

        let Some((m, doc)) = lines.next() else { break };

        if op == "update" {
            continue;
        }

        if out.len() >= MAX_BATCH_EVENTS {
            return Err(ClefError::TooManyEvents(MAX_BATCH_EVENTS));
        }

        let Ok(Value::Object(mut doc)) = serde_json::from_str::<Value>(doc) else {
            return Err(ClefError::NotAnObject(m + 1));
        };

        if let Some(index) = meta.get("_index").and_then(Value::as_str) {
            doc.insert("es.index".into(), Value::String(index.to_owned()));
        }

        out.push(json_event(flatten_ecs(doc), cx));
    }

    Ok(out)
}

/// Lifts nested ECS objects Forge reads (`log.level`, `error.message`,
/// `error.stack_trace`, `trace.id`, `span.id`) to dotted keys.
fn flatten_ecs(mut doc: Map<String, Value>) -> Map<String, Value> {
    for (parent, child) in
        [("log", "level"), ("error", "message"), ("error", "stack_trace"), ("trace", "id"), ("span", "id")]
    {
        let v = doc.get_mut(parent).and_then(Value::as_object_mut).and_then(|o| o.remove(child));

        if let Some(v) = v {
            doc.insert(format!("{parent}.{child}"), v);
        }

        if doc.get(parent).and_then(Value::as_object).is_some_and(Map::is_empty) {
            doc.remove(parent);
        }
    }

    doc
}

/// A level from a string (`"warn"`) or a number: pino's 10–60 or an OTLP
/// severity number. Another number stays as text, for the nearest level.
fn level_of(v: Option<Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s),
        Value::Number(n) => {
            let n = n.as_i64()?;
            let name = match n {
                25.. if n % 10 != 0 || n > 60 => return Some(n.to_string()),
                10 => "verbose",
                20 => "debug",
                30 => "information",
                40 => "warning",
                50 => "error",
                60 => "fatal",
                n => otlp_severity(n)?,
            };

            Some(name.to_owned())
        }
        _ => None,
    }
}

/// RFC 3339 text, or an epoch number in seconds or milliseconds.
fn json_time(v: &Value) -> Option<i64> {
    match v {
        Value::String(s) => parse_rfc3339_ms(s),
        Value::Number(n) => {
            let f = n.as_f64()?;

            // Seconds until the year 2286; milliseconds after.
            let ms = if f < 1e10 { f * 1000.0 } else { f };

            #[allow(clippy::cast_possible_truncation, reason = "bounded epoch values")]
            Some(ms as i64).filter(|ms| *ms > 0)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logs::LogLevel;
    use crate::{ServiceId, Timestamp};

    fn cx() -> IngestContext {
        IngestContext { service_id: ServiceId::new(), server_id: None, node_ts: None, now: Timestamp(1_000) }
    }

    #[test]
    fn otlp_json_records_become_events() {
        let body = serde_json::json!({ "resourceLogs": [{
            "resource": { "attributes": [
                { "key": "service.name", "value": { "stringValue": "api" } },
                { "key": "deployment.environment", "value": { "stringValue": "prod" } },
            ] },
            "scopeLogs": [{
                "scope": { "name": "Orders.Controller" },
                "logRecords": [{
                    "timeUnixNano": "1700000000123000000",
                    "severityNumber": 17, "severityText": "Error",
                    "body": { "stringValue": "order 7 failed" },
                    "attributes": [
                        { "key": "order.id", "value": { "intValue": "7" } },
                        { "key": "exception.type", "value": { "stringValue": "System.IO.IOException" } },
                        { "key": "exception.message", "value": { "stringValue": "disk" } },
                        { "key": "exception.stacktrace", "value": { "stringValue": "   at Orders.Save()" } },
                    ],
                    "traceId": "5B8EFFF798038103D269B633813FC60C", "spanId": "EEE19B7EC3C1B174",
                }, {
                    "observedTimeUnixNano": 1700000001000000000u64, "severityText": "warn",
                    "body": { "kvlistValue": { "values": [{ "key": "a", "value": { "boolValue": true } }] } },
                    "traceId": "00000000000000000000000000000000",
                }],
            }],
        }] })
        .to_string();
        let e = parse_otlp_json(&body, cx()).unwrap();

        assert_eq!(e.len(), 2);
        assert_eq!(
            (e[0].level, e[0].message.as_str(), e[0].ts),
            (LogLevel::Error, "order 7 failed", Timestamp(1_700_000_000_123))
        );
        assert_eq!(e[0].trace_id.as_deref(), Some("5b8efff798038103d269b633813fc60c"));
        assert_eq!(e[0].span_id.as_deref(), Some("eee19b7ec3c1b174"));
        assert_eq!(e[0].properties["service.name"], "api");
        assert_eq!(e[0].properties["order.id"], 7);
        assert_eq!(e[0].properties["otel.scope"], "Orders.Controller");
        assert_eq!(e[0].exception.as_deref(), Some("System.IO.IOException: disk\n   at Orders.Save()"));
        assert!(!e[0].properties.contains_key("exception.type"));
        assert_eq!((e[1].level, e[1].ts), (LogLevel::Warning, Timestamp(1_700_000_001_000)));
        assert_eq!(e[1].message, r#"{"a":true}"#);
        assert!(e[1].trace_id.is_none(), "an all-zero trace id is no trace");
        assert!(parse_otlp_json(r#"{"x":1}"#, cx()).is_err());
    }

    #[test]
    fn ingest_paths_name_their_format_and_bulk_replies_list_items() {
        use crate::spool::BodyFormat;

        assert_eq!(format_of("/v1/logs"), Some(BodyFormat::OtlpJson));
        assert_eq!(format_of("/loki/api/v1/push"), Some(BodyFormat::LokiJson));
        assert_eq!(format_of("/_bulk"), Some(BodyFormat::EsBulk));
        assert_eq!(format_of("/logs-app.2026/_bulk"), Some(BodyFormat::EsBulk));
        assert_eq!(format_of("/a/b/_bulk"), None);
        assert_eq!(format_of("/api/v1/logs"), None);

        let reply: Value = serde_json::from_str(&es_bulk_reply(
            "{\"index\":{}}\n{\"message\":\"a\"}\n{\"delete\":{\"_id\":\"1\"}}\n{\"create\":{}}\n{\"message\":\"b\"}\n",
        ))
        .unwrap();
        assert_eq!(reply["errors"], false);
        assert_eq!(
            reply["items"],
            serde_json::json!([{ "index": { "status": 201 } }, { "delete": { "status": 200 } }, { "create": { "status": 201 } }])
        );
    }

    #[test]
    fn loki_pushes_become_events() {
        let body = serde_json::json!({ "streams": [{
            "stream": { "job": "web", "level": "warn" },
            "values": [
                ["1700000000123000000", "slow request", { "trace_id": "abc" }],
                ["1700000001000000000", "level=error msg=\"db down\""],
            ],
        }, {
            "stream": { "job": "cron" },
            "values": [["1700000002000000000", "[16:59:23 ERR] job failed"]],
        }] })
        .to_string();
        let e = parse_loki_json(&body, cx()).unwrap();

        assert_eq!(e.len(), 3);
        assert_eq!(
            (e[0].level, e[0].message.as_str(), e[0].ts),
            (LogLevel::Warning, "slow request", Timestamp(1_700_000_000_123))
        );
        assert_eq!((e[0].properties["job"].as_str(), e[0].properties["trace_id"].as_str()), (Some("web"), Some("abc")));
        assert_eq!(e[1].level, LogLevel::Warning, "the stream label wins");
        assert_eq!(e[1].message, "db down");
        assert_eq!((e[2].level, e[2].message.as_str()), (LogLevel::Error, "job failed"));
    }

    #[test]
    fn es_bulk_documents_become_events() {
        let body = concat!(
            r#"{"index":{"_index":"logs-app"}}"#,
            "\n",
            r#"{"@timestamp":"2023-11-14T22:13:20Z","log":{"level":"error"},"message":"boom","error":{"stack_trace":"at x"},"host":{"name":"h1"}}"#,
            "\n",
            r#"{"delete":{"_id":"1"}}"#,
            "\n",
            r#"{"create":{}}"#,
            "\n",
            r#"{"message":"second","trace":{"id":"t1"}}"#,
            "\n",
            r#"{"update":{"_id":"2"}}"#,
            "\n",
            r#"{"doc":{"x":1}}"#,
            "\n",
        );
        let e = parse_es_bulk(body, cx()).unwrap();

        assert_eq!(e.len(), 2);
        assert_eq!(
            (e[0].level, e[0].message.as_str(), e[0].ts),
            (LogLevel::Error, "boom", Timestamp(1_700_000_000_000))
        );
        assert_eq!(e[0].exception.as_deref(), Some("at x"));
        assert_eq!(e[0].properties["es.index"], "logs-app");
        assert_eq!(e[0].properties["host"]["name"], "h1");
        assert!(!e[0].properties.contains_key("log"), "an emptied ECS object is dropped");
        assert_eq!((e[1].message.as_str(), e[1].trace_id.as_deref()), ("second", Some("t1")));
    }

    #[test]
    fn ndjson_lines_from_common_loggers_become_events() {
        let body = concat!(
            r#"{"level":50,"time":1700000000123,"msg":"pino failed","err":"Error: boom","reqId":"r1"}"#,
            "\n",
            r#"{"time":"2023-11-14T22:13:20Z","level":"WARN","msg":"slog slow","ms":812}"#,
            "\n\n",
            r#"{"ts":1700000000.5,"level":"info","message":"zap seconds"}"#,
        );
        let e = parse_ndjson(body, cx()).unwrap();

        assert_eq!(e.len(), 3);
        assert_eq!((e[0].level, e[0].message.as_str()), (LogLevel::Error, "pino failed"));
        assert_eq!((e[0].ts, e[0].exception.as_deref()), (Timestamp(1_700_000_000_123), Some("Error: boom")));
        assert_eq!(e[0].properties["reqId"], "r1");
        assert_eq!((e[1].level, e[1].ts), (LogLevel::Warning, Timestamp(1_700_000_000_000)));
        assert_eq!(e[2].ts, Timestamp(1_700_000_000_500));
        assert_eq!(parse_ndjson("{}\nnot json", cx()).unwrap_err(), ClefError::NotAnObject(2));
    }
}
