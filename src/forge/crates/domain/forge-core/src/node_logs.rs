//! Logs the node receives without an ingest key: syslog (RFC 5424 and
//! RFC 3164) and GELF. Each message names its sender (syslog APP-NAME or
//! TAG, GELF `_service`); the analytics worker matches that name against
//! the services placed on the node (D-188), and an unmatched message stays
//! the node's, like an unattributed container line.

use serde_json::{Map, Value};

use crate::logs::{Base, LogEvent, LogSource, Parts, finish, parse_rfc3339_ms};
use crate::{ServerId, Timestamp};

/// Longest syslog or GELF message read (bytes).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// What the node knows about a message besides its text.
#[derive(Debug, Clone, Copy)]
pub struct NodeContext {
    pub server_id: ServerId,
    /// When the node received it.
    pub node_ts: Timestamp,
    pub now: Timestamp,
}

/// A parsed message: the name it gives its sender and the event (without a
/// service yet).
#[derive(Debug, Clone)]
pub struct NodeMessage {
    pub app: Option<String>,
    pub event: LogEvent,
}

/// The level name of a syslog severity (0 emergency … 7 debug).
#[must_use]
pub fn syslog_level(severity: u8) -> &'static str {
    match severity {
        0..=2 => "fatal",
        3 => "error",
        4 => "warning",
        5 | 6 => "information",
        _ => "debug",
    }
}

/// How far a keyless message's own time may be from when the node got it;
/// further, the node's time is used and the claimed one kept as a property.
const MAX_SKEW_MS: i64 = 24 * 3600 * 1000;

/// The message's own time unless it is more than [`MAX_SKEW_MS`] from the
/// node's receive time (a keyless sender can't backdate events).
fn trusted_time(ts: Option<i64>, cx: NodeContext, props: &mut Map<String, Value>) -> i64 {
    match ts {
        Some(t) if (t - cx.node_ts.0).abs() <= MAX_SKEW_MS => t,
        Some(t) => {
            props.insert("claimed_time".into(), Value::from(t));
            cx.node_ts.0
        }
        None => cx.node_ts.0,
    }
}

fn base(cx: NodeContext) -> Base {
    Base { service_id: None, server_id: Some(cx.server_id), node_ts: Some(cx.node_ts), now: cx.now }
}

fn nil(s: &str) -> Option<String> {
    (s != "-" && !s.is_empty()).then(|| s.to_owned())
}

/// Splits one space-separated field off the front of `s`.
fn field(s: &str) -> (&str, &str) {
    match s.split_once(' ') {
        Some((a, b)) => (a, b),
        None => (s, ""),
    }
}

/// Parses one syslog message: `<PRI>` then RFC 5424 (`1 TIMESTAMP HOST APP
/// PROCID MSGID [SD] MSG`) or RFC 3164 (`Mmm dd hh:mm:ss HOST TAG[pid]:
/// MSG`). Structured data becomes `sd.<id>.<param>` properties. `None`
/// for a line without a valid `<PRI>`.
#[must_use]
pub fn parse_syslog(line: &str, cx: NodeContext) -> Option<NodeMessage> {
    let line = line.trim_end_matches(['\n', '\r', '\0']);
    let rest = line.strip_prefix('<')?;
    let (pri, rest) = rest.split_once('>')?;
    let pri: u16 = pri.parse().ok().filter(|p| *p <= 191)?;
    let severity = u8::try_from(pri % 8).ok()?;
    let mut props = Map::new();
    props.insert("syslog.facility".into(), Value::from(pri / 8));

    let (ts, host, app, message) = if let Some(r) = rest.strip_prefix("1 ") {
        let (ts, r) = field(r);
        let (host, r) = field(r);
        let (app, r) = field(r);
        let (procid, r) = field(r);
        let (msgid, r) = field(r);
        let (sd, msg) = structured_data(r);

        for (k, v) in sd {
            props.insert(k, v);
        }

        if let Some(p) = nil(procid) {
            props.insert("syslog.procid".into(), Value::String(p));
        }

        if let Some(m) = nil(msgid) {
            props.insert("syslog.msgid".into(), Value::String(m));
        }

        (parse_rfc3339_ms(ts), nil(host), nil(app), msg.trim_start_matches('\u{feff}').to_owned())
    } else {
        rfc3164(rest, &mut props)
    };

    if let Some(h) = &host {
        props.insert("host".into(), Value::String(h.clone()));
    }

    let ts = trusted_time(ts, cx, &mut props);
    let event = finish(
        base(cx),
        Parts {
            ts: Some(ts),
            level: Some(syslog_level(severity).to_owned()),
            template: None,
            message: Some(message),
            exception: None,
            event_id: None,
            trace_id: None,
            span_id: None,
            props,
        },
    );

    Some(NodeMessage { app, event: syslog_source(event) })
}

/// RFC 3164 after `<PRI>`: the time has no year, so the node's receive
/// time is kept; `TAG[pid]:` names the app.
fn rfc3164(rest: &str, props: &mut Map<String, Value>) -> (Option<i64>, Option<String>, Option<String>, String) {
    // `Mmm dd hh:mm:ss ` is 16 characters (the day is space-padded).
    let has_time = rest.len() > 16
        && rest.is_char_boundary(16)
        && rest.as_bytes()[3] == b' '
        && rest.as_bytes()[9] == b':'
        && rest.as_bytes()[12] == b':';
    let rest = if has_time { &rest[16..] } else { rest };
    let (host, rest) = if has_time { field(rest) } else { ("", rest) };

    let (app, message) = match rest.split_once(": ") {
        Some((tag, msg)) if !tag.contains(' ') && tag.len() <= 64 => {
            let (name, pid) = match tag.split_once('[') {
                Some((n, p)) => (n, p.strip_suffix(']')),
                None => (tag, None),
            };

            if let Some(p) = pid {
                props.insert("syslog.procid".into(), Value::String(p.to_owned()));
            }

            (nil(name), msg.to_owned())
        }
        _ => (None, rest.to_owned()),
    };

    (None, nil(host), app, message)
}

/// RFC 5424 structured data (`-` or `[id k="v" …]…`) as properties, and the
/// message after it.
fn structured_data(s: &str) -> (Vec<(String, Value)>, &str) {
    if let Some(msg) = s.strip_prefix('-') {
        return (Vec::new(), msg.strip_prefix(' ').unwrap_or(msg));
    }

    let mut out = Vec::new();
    let mut rest = s;

    while let Some(r) = rest.strip_prefix('[') {
        let Some(end) = element_end(r) else { break };
        let element = &r[..end];
        let (id, mut params) = field(element);

        while let Some(eq) = params.find("=\"") {
            let key = params[..eq].trim();
            let value_start = &params[eq + 2..];
            let Some(close) = closing(value_start) else { break };
            let value = value_start[..close].replace("\\\"", "\"").replace("\\]", "]").replace("\\\\", "\\");
            out.push((format!("sd.{id}.{key}"), Value::String(value)));
            params = &value_start[close + 1..];
        }

        rest = &r[end + 1..];
    }

    (out, rest.strip_prefix(' ').unwrap_or(rest))
}

/// The index of the `]` that ends an SD element, skipping escaped ones and
/// ones inside quotes.
fn element_end(s: &str) -> Option<usize> {
    let (mut quoted, mut escaped) = (false, false);

    for (i, c) in s.char_indices() {
        match c {
            '\\' if !escaped => {
                escaped = true;
                continue;
            }
            '"' if !escaped => quoted = !quoted,
            ']' if !escaped && !quoted => return Some(i),
            _ => {}
        }

        escaped = false;
    }

    None
}

/// The index of the closing `"` of a parameter value.
fn closing(s: &str) -> Option<usize> {
    let mut escaped = false;

    for (i, c) in s.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(i),
            _ => escaped = false,
        }
    }

    None
}

fn syslog_source(mut e: LogEvent) -> LogEvent {
    e.source = LogSource::Syslog;
    e
}

/// GELF fields that name the sending service, in order of preference.
const GELF_APP_FIELDS: [&str; 3] = ["_service", "_forge.app", "_forge_app"];

/// Parses one GELF message (JSON: `short_message`, `full_message`,
/// `timestamp` in seconds, `level` as a syslog severity, `host`, and
/// `_`-prefixed additional fields, which become properties without the
/// underscore). `None` for anything that is not a JSON object.
#[must_use]
pub fn parse_gelf(text: &str, cx: NodeContext) -> Option<NodeMessage> {
    let Value::Object(mut o) = serde_json::from_str::<Value>(text.trim_end_matches('\0')).ok()? else {
        return None;
    };

    let app = GELF_APP_FIELDS.iter().find_map(|k| o.remove(*k)?.as_str().map(str::to_owned)).filter(|s| !s.is_empty());
    let message = o.remove("short_message").and_then(|v| v.as_str().map(str::to_owned));
    let full = o.remove("full_message").and_then(|v| v.as_str().map(str::to_owned));
    #[allow(clippy::cast_possible_truncation)] // reason: bounded epoch seconds
    let ts = o.remove("timestamp").and_then(|v| v.as_f64()).map(|s| (s * 1000.0) as i64).filter(|ms| *ms > 0);
    let level = o
        .remove("level")
        .and_then(|v| v.as_u64())
        .and_then(|l| u8::try_from(l).ok())
        .map(|l| syslog_level(l).to_owned());
    o.remove("version");

    let mut props: Map<String, Value> = o
        .into_iter()
        .map(|(k, v)| (k.strip_prefix('_').map_or_else(|| k.clone(), str::to_owned), v))
        .filter(|(k, _)| k != "id")
        .collect();
    let ts = trusted_time(ts, cx, &mut props);

    // A full message that only repeats the short one adds nothing.
    let exception = full.filter(|f| message.as_deref() != Some(f.as_str()));

    let mut event = finish(
        base(cx),
        Parts {
            ts: Some(ts),
            level,
            template: None,
            message,
            exception,
            event_id: None,
            trace_id: None,
            span_id: None,
            props,
        },
    );
    event.source = LogSource::Gelf;

    Some(NodeMessage { app, event })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: tests
mod tests {
    use super::*;
    use crate::logs::LogLevel;

    fn cx() -> NodeContext {
        NodeContext { server_id: ServerId::new(), node_ts: Timestamp(5_000), now: Timestamp(9_000) }
    }

    #[test]
    fn rfc5424_messages_are_read() {
        let m = parse_syslog(
            r#"<165>1 2023-11-14T22:13:20.123Z lab-a.example api 812 ID47 [exampleSDID@32473 iut="3" eventSource="App\"x\""][meta seq="1"] BOMorder 7 placed"#
                .replace("BOM", "\u{feff}")
                .as_str(),
            cx(),
        )
        .unwrap();

        assert_eq!(m.app.as_deref(), Some("api"));
        assert_eq!((m.event.level, m.event.message.as_str()), (LogLevel::Information, "order 7 placed"));
        assert_eq!(m.event.ts, Timestamp(5_000), "a time far from the node's is not believed");
        assert_eq!(m.event.properties["claimed_time"], 1_700_000_000_123_i64);
        assert_eq!(m.event.properties["sd.exampleSDID@32473.eventSource"], r#"App"x""#);
        assert_eq!(m.event.properties["sd.meta.seq"], "1");
        assert_eq!(m.event.properties["host"], "lab-a.example");
        assert_eq!(m.event.properties["syslog.facility"], 20);
        assert_eq!(m.event.source, LogSource::Syslog);
        assert!(m.event.service_id.is_none(), "the worker attributes it");

        let nil = parse_syslog("<11>1 - - - - - - disk failed", cx()).unwrap();
        assert_eq!((nil.app, nil.event.level, nil.event.message.as_str()), (None, LogLevel::Error, "disk failed"));
        assert_eq!(nil.event.ts, Timestamp(5_000), "no time: the node's");
    }

    #[test]
    fn rfc3164_messages_are_read() {
        let m =
            parse_syslog("<34>Oct 11 22:14:15 lab-b su[230]: 'su root' failed for ops on /dev/pts/8", cx()).unwrap();
        assert_eq!(m.app.as_deref(), Some("su"));
        assert_eq!(
            (m.event.level, m.event.message.as_str()),
            (LogLevel::Fatal, "'su root' failed for ops on /dev/pts/8")
        );
        assert_eq!(m.event.properties["syslog.procid"], "230");
        assert_eq!(m.event.properties["host"], "lab-b");

        // `logger -t api hello` over a local socket has no host or time.
        let l = parse_syslog("<13>api: hello", cx()).unwrap();
        assert_eq!((l.app.as_deref(), l.event.message.as_str()), (Some("api"), "hello"));
        assert!(parse_syslog("no priority", cx()).is_none());
        assert!(parse_syslog("<999>1 - - - - - - x", cx()).is_none());
    }

    #[test]
    fn gelf_messages_are_read() {
        let m = parse_gelf(
            r#"{"version":"1.1","host":"lab-c","short_message":"boom","full_message":"boom\n  at x","timestamp":1700000000.5,"level":3,"_service":"prod/api","_container_name":"/api-1","_id":"x"}"#,
            cx(),
        )
        .unwrap();
        assert_eq!(m.app.as_deref(), Some("prod/api"));
        assert_eq!((m.event.level, m.event.message.as_str()), (LogLevel::Error, "boom"));
        assert_eq!((m.event.ts, m.event.exception.as_deref()), (Timestamp(5_000), Some("boom\n  at x")));
        assert_eq!(m.event.properties["container_name"], "/api-1");
        assert_eq!(m.event.properties["host"], "lab-c");
        assert!(!m.event.properties.contains_key("id") && !m.event.properties.contains_key("service"));
        assert_eq!(m.event.source, LogSource::Gelf);
        assert!(parse_gelf("[1]", cx()).is_none());
    }
}
