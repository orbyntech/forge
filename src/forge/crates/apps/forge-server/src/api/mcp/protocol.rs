//! MCP wire protocol: strict JSON-RPC envelope parsing and protocol-era
//! selection for the one `POST /mcp` route (D-207).
//!
//! Two eras share the endpoint:
//! - **Legacy** (2025-11-25 and earlier): an `initialize` handshake, then
//!   requests that may omit the `MCP-Protocol-Version` header.
//! - **Modern** (2026-07-28): no handshake; every request carries its
//!   version and capabilities in `params._meta` and mirrors the version,
//!   method and tool name in HTTP headers, which must match the body.
//!
//! Everything here is pure: no I/O and no authority. Headers are checked
//! against the body; they are never used to decide what a call may do.

use std::collections::HashSet;
use std::fmt;

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};

/// Revisions spoken without a handshake, newest first.
pub const MODERN_VERSIONS: &[&str] = &["2026-07-28"];
/// Revisions negotiated through `initialize`, newest first. 2024-11-05 is
/// a handshake alias only: its HTTP+SSE transport is not served (D-207).
pub const LEGACY_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// `_meta` key of a modern request: its protocol revision (required).
pub const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// `_meta` key of a modern request: what the client supports (required).
pub const META_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
/// `_meta` key of a modern request: the client's self-description (optional,
/// never trusted).
pub const META_CLIENT_INFO: &str = "io.modelcontextprotocol/clientInfo";
/// `_meta` key of a modern result naming this server.
pub const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

/// JSON-RPC: the body is not JSON.
pub const PARSE_ERROR: i64 = -32700;
/// JSON-RPC: not a valid message.
pub const INVALID_REQUEST: i64 = -32600;
/// JSON-RPC: no such method.
pub const METHOD_NOT_FOUND: i64 = -32601;
/// JSON-RPC: bad parameters (also missing modern `_meta`, unknown tool).
pub const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC: the server failed; the agent may try again.
pub const INTERNAL_ERROR: i64 = -32603;
/// MCP: an HTTP header mirror is missing or differs from the body.
pub const HEADER_MISMATCH: i64 = -32020;
/// MCP: the requested modern revision is not spoken here.
pub const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;

/// Longest method name, request id string and header value accepted.
const MAX_TOKEN_LEN: usize = 256;

/// A request that failed before it reached a method: the HTTP status and
/// JSON-RPC error to answer with.
#[derive(Debug, Clone, PartialEq)]
pub struct Fail {
    pub status: StatusCode,
    pub id: Value,
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl Fail {
    /// An error without a request id.
    pub fn new(status: StatusCode, code: i64, message: impl Into<String>) -> Self {
        Self { status, id: Value::Null, code, message: message.into(), data: None }
    }

    /// Echoes the request's id.
    pub fn with_id(mut self, id: &Value) -> Self {
        self.id = id.clone();
        self
    }

    /// Adds `error.data`.
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        let mut error = json!({ "code": self.code, "message": self.message });

        if let Some(d) = self.data {
            error["data"] = d;
        }

        (self.status, Json(json!({ "jsonrpc": "2.0", "id": self.id, "error": error }))).into_response()
    }
}

/// One validated JSON-RPC message.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Has an id (a string or an integer) and expects a reply.
    Request { id: Value, method: String, params: Map<String, Value> },
    /// No id; never answered and never runs a tool.
    Notification { method: String },
    /// A reply the client sent to the server (legacy clients only).
    Response,
}

impl Message {
    fn method(&self) -> Option<&str> {
        match self {
            Self::Request { method, .. } | Self::Notification { method } => Some(method.as_str()),
            Self::Response => None,
        }
    }

    fn meta(&self) -> Option<&Map<String, Value>> {
        match self {
            Self::Request { params, .. } => params.get("_meta").and_then(Value::as_object),
            _ => None,
        }
    }
}

/// The protocol era a request speaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Era {
    Legacy,
    Modern,
}

/// Rejects JSON with a repeated object key anywhere, which `Value` would
/// otherwise resolve silently to the last one.
struct NoDuplicates;

impl<'de> Deserialize<'de> for NoDuplicates {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(NoDuplicatesVisitor)
    }
}

struct NoDuplicatesVisitor;

impl<'de> Visitor<'de> for NoDuplicatesVisitor {
    type Value = NoDuplicates;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<NoDuplicates, E> {
        Ok(NoDuplicates)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<NoDuplicates, E> {
        Ok(NoDuplicates)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<NoDuplicates, E> {
        Ok(NoDuplicates)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<NoDuplicates, E> {
        Ok(NoDuplicates)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<NoDuplicates, E> {
        Ok(NoDuplicates)
    }

    fn visit_unit<E: de::Error>(self) -> Result<NoDuplicates, E> {
        Ok(NoDuplicates)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<NoDuplicates, A::Error> {
        while a.next_element::<NoDuplicates>()?.is_some() {}

        Ok(NoDuplicates)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<NoDuplicates, A::Error> {
        let mut seen = HashSet::new();

        while let Some(k) = a.next_key::<String>()? {
            if !seen.insert(k) {
                return Err(de::Error::custom("duplicate object key"));
            }

            a.next_value::<NoDuplicates>()?;
        }

        Ok(NoDuplicates)
    }
}

/// Parses one JSON-RPC 2.0 message: valid UTF-8 JSON, a single object (no
/// batches, no trailing data, no repeated keys), `jsonrpc: "2.0"`, a string
/// or integer id and object params.
pub fn parse(body: &[u8]) -> Result<Message, Fail> {
    let bad = |m: &str| Fail::new(StatusCode::BAD_REQUEST, INVALID_REQUEST, m);

    if serde_json::from_slice::<NoDuplicates>(body).is_err() {
        // Tell malformed JSON apart from valid JSON with a repeated key.
        return Err(match serde_json::from_slice::<Value>(body) {
            Ok(_) => bad("duplicate object key"),
            Err(_) => Fail::new(StatusCode::BAD_REQUEST, PARSE_ERROR, "parse error"),
        });
    }

    let msg: Value =
        serde_json::from_slice(body).map_err(|_| Fail::new(StatusCode::BAD_REQUEST, PARSE_ERROR, "parse error"))?;

    let Value::Object(mut obj) = msg else {
        return Err(bad("send one JSON-RPC message (no batches)"));
    };

    let id = obj.remove("id");

    let id_ok = |id: &Value| match id {
        Value::String(s) => s.len() <= MAX_TOKEN_LEN,
        Value::Number(n) => n.is_i64() || n.is_u64(),
        _ => false,
    };

    if let Some(id) = &id
        && !id_ok(id)
    {
        return Err(bad("id must be a string or an integer"));
    }

    let fail = |m: &str| match &id {
        Some(i) => bad(m).with_id(i),
        None => bad(m),
    };

    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(fail("jsonrpc must be \"2.0\""));
    }

    let Some(method) = obj.get("method") else {
        // A reply from the client: an id and exactly one of result or error.
        return match (id.is_some(), obj.contains_key("result"), obj.contains_key("error")) {
            (true, true, false) | (true, false, true) => Ok(Message::Response),
            _ => Err(fail("not a JSON-RPC request, notification or response")),
        };
    };

    let Some(method) = method.as_str().filter(|m| !m.is_empty() && m.len() <= MAX_TOKEN_LEN).map(str::to_owned) else {
        return Err(fail("method must be a non-empty string"));
    };

    let params = match obj.remove("params") {
        // Some older clients send `"params": null` for "no parameters".
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(p)) => p,
        Some(_) => return Err(fail("params must be an object")),
    };

    Ok(match id {
        Some(id) => Message::Request { id, method, params },
        None => Message::Notification { method },
    })
}

/// The single value of header `name`; `Err` when it is repeated or not
/// visible text.
fn single<'a>(headers: &'a HeaderMap, name: &str) -> Result<Option<&'a str>, ()> {
    let mut all = headers.get_all(name).iter();
    let first = all.next();

    if all.next().is_some() {
        return Err(());
    }

    match first {
        None => Ok(None),
        Some(v) => v.to_str().map(Some).map_err(|_| ()),
    }
}

/// Decodes a header value that may use the `=?base64?…?=` sentinel.
pub fn decode_header_value(v: &str) -> Option<String> {
    if v.len() > MAX_TOKEN_LEN * 2 {
        return None;
    }

    if let Some(inner) = v.strip_prefix("=?base64?").and_then(|r| r.strip_suffix("?=")) {
        let raw = base64::engine::general_purpose::STANDARD.decode(inner).ok()?;

        return String::from_utf8(raw).ok();
    }

    Some(v.to_owned())
}

/// Picks the era of a message. Modern if the version header names a
/// modern revision, the request carries modern `_meta`, or it is
/// `server/discover`; a marker can never be dropped to fall back to legacy.
pub fn select(headers: &HeaderMap, msg: &Message) -> Result<Era, Fail> {
    let header = single(headers, "mcp-protocol-version");
    let meta_version = msg.meta().is_some_and(|m| m.contains_key(META_VERSION));
    let modern = meta_version
        || msg.method() == Some("server/discover")
        || matches!(header, Ok(Some(v)) if MODERN_VERSIONS.contains(&v));

    if modern {
        return Ok(Era::Modern);
    }

    // Legacy: a header, when sent, must name a revision this server speaks.
    match header {
        Ok(None) => Ok(Era::Legacy),
        Ok(Some(v)) if LEGACY_VERSIONS.contains(&v) => Ok(Era::Legacy),
        _ => Err(Fail::new(StatusCode::BAD_REQUEST, INVALID_REQUEST, "unsupported MCP-Protocol-Version")),
    }
}

fn mismatch(id: &Value, what: &str) -> Fail {
    Fail::new(StatusCode::BAD_REQUEST, HEADER_MISMATCH, format!("{what} header is missing or does not match the body"))
        .with_id(id)
}

/// Checks a modern message: required `_meta`, then the mirrored headers,
/// then the version. Returns nothing; the body stays authoritative.
pub fn check_modern(headers: &HeaderMap, msg: &Message) -> Result<(), Fail> {
    let id = match msg {
        Message::Request { id, .. } => id.clone(),
        _ => Value::Null,
    };

    let Some(method) = msg.method() else {
        return Err(Fail::new(StatusCode::BAD_REQUEST, INVALID_REQUEST, "clients must not send responses"));
    };

    let invalid = |m: &str| Fail::new(StatusCode::BAD_REQUEST, INVALID_PARAMS, m).with_id(&id);

    // Requests carry their version and capabilities; notifications need
    // only the headers.
    let version = match msg {
        Message::Request { params, .. } => {
            let Some(meta) = params.get("_meta").and_then(Value::as_object) else {
                return Err(invalid("params._meta is required"));
            };

            let Some(v) = meta.get(META_VERSION).and_then(Value::as_str) else {
                return Err(invalid("_meta protocolVersion must be a string"));
            };

            if !meta.get(META_CAPABILITIES).is_some_and(Value::is_object) {
                return Err(invalid("_meta clientCapabilities must be an object"));
            }

            if let Some(info) = meta.get(META_CLIENT_INFO) {
                let field = |k: &str| info.get(k).and_then(Value::as_str).is_some();

                if !(field("name") && field("version")) {
                    return Err(invalid("_meta clientInfo needs a name and a version"));
                }
            }

            Some(v.to_owned())
        }
        _ => None,
    };

    let header = single(headers, "mcp-protocol-version").map_err(|()| mismatch(&id, "MCP-Protocol-Version"))?;

    match (&version, header) {
        (Some(v), Some(h)) if v == h => {}
        (None, Some(_)) => {}
        _ => return Err(mismatch(&id, "MCP-Protocol-Version")),
    }

    if let Some(v) = version.as_deref().or(header)
        && !MODERN_VERSIONS.contains(&v)
    {
        return Err(Fail::new(StatusCode::BAD_REQUEST, UNSUPPORTED_PROTOCOL_VERSION, "unsupported protocol version")
            .with_id(&id)
            .with_data(json!({ "supported": MODERN_VERSIONS, "requested": v })));
    }

    let mcp_method = single(headers, "mcp-method").map_err(|()| mismatch(&id, "Mcp-Method"))?;

    if mcp_method != Some(method) {
        return Err(mismatch(&id, "Mcp-Method"));
    }

    // Named calls mirror the name; the header is decoded and must match.
    if let Message::Request { params, .. } = msg
        && matches!(method, "tools/call" | "prompts/get" | "resources/read")
    {
        let body = params.get(if method == "resources/read" { "uri" } else { "name" }).and_then(Value::as_str);
        let name = single(headers, "mcp-name").map_err(|()| mismatch(&id, "Mcp-Name"))?;

        if body.is_none() || name.and_then(decode_header_value).as_deref() != body {
            return Err(mismatch(&id, "Mcp-Name"));
        }
    }

    Ok(())
}

/// Content negotiation: a body that is not JSON gets 415, and an `Accept`
/// that refuses JSON gets 406. Missing headers are allowed (older clients).
pub fn check_media(headers: &HeaderMap) -> Result<(), StatusCode> {
    if let Some(ct) = headers.get(header::CONTENT_TYPE) {
        let essence = ct.to_str().unwrap_or_default().split(';').next().unwrap_or_default().trim();

        if !essence.eq_ignore_ascii_case("application/json") {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
    }

    let accepts: Vec<&HeaderValue> = headers.get_all(header::ACCEPT).iter().collect();

    if accepts.is_empty() {
        return Ok(());
    }

    let json_ok = accepts
        .into_iter()
        .flat_map(|v| v.to_str().unwrap_or_default().split(','))
        .any(|item| {
            let mut parts = item.split(';');
            let range = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
            let refused = parts.any(|p| {
                let p = p.trim();
                p.strip_prefix("q=").and_then(|q| q.trim().parse::<f32>().ok()) == Some(0.0)
            });

            !refused && matches!(range.as_str(), "application/json" | "application/*" | "*/*")
        });

    if json_ok { Ok(()) } else { Err(StatusCode::NOT_ACCEPTABLE) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut m = HeaderMap::new();

        for (k, v) in pairs {
            m.append(
                axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap_or_else(|_| unreachable!()),
                HeaderValue::from_str(v).unwrap_or_else(|_| unreachable!()),
            );
        }

        m
    }

    fn modern(method: &str, params: Value) -> Message {
        let mut p = params.as_object().cloned().unwrap_or_default();
        p.insert("_meta".into(), json!({ META_VERSION: "2026-07-28", META_CAPABILITIES: {} }));

        Message::Request { id: json!(1), method: method.into(), params: p }
    }

    fn code(r: Result<impl fmt::Debug, Fail>) -> i64 {
        r.err().map(|f| f.code).unwrap_or_default()
    }

    #[test]
    fn envelopes_are_strict() {
        assert_eq!(code(parse(b"{")), PARSE_ERROR);
        assert_eq!(code(parse(b"\xff")), PARSE_ERROR);
        assert_eq!(code(parse(b"[]")), INVALID_REQUEST, "no batches");
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0","id":1,"method":"ping"} {}"#)), PARSE_ERROR, "trailing data");
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}"#)), INVALID_REQUEST);
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0","id":1,"method":"x","params":{"a":1,"a":2}}"#)), INVALID_REQUEST);

        for id in ["null", "true", "1.5", "{}", "[]"] {
            let body = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#);
            assert_eq!(code(parse(body.as_bytes())), INVALID_REQUEST, "{id}");
        }

        assert_eq!(code(parse(br#"{"id":1,"method":"ping"}"#)), INVALID_REQUEST, "jsonrpc required");
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0","id":1,"method":""}"#)), INVALID_REQUEST);
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0","id":1,"method":"x","params":[]}"#)), INVALID_REQUEST);
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0"}"#)), INVALID_REQUEST, "nothing to do");
        assert_eq!(code(parse(br#"{"jsonrpc":"2.0","id":1,"result":{},"error":{}}"#)), INVALID_REQUEST);

        // Ids keep their type.
        let Ok(Message::Request { id, .. }) = parse(br#"{"jsonrpc":"2.0","id":"a","method":"ping"}"#) else {
            unreachable!()
        };

        assert_eq!(id, json!("a"));

        let Ok(Message::Request { id, .. }) = parse(br#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#) else {
            unreachable!()
        };

        assert_eq!(id, json!(7));

        assert!(matches!(
            parse(br#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"x"}}"#),
            Ok(Message::Notification { .. })
        ));
        assert_eq!(parse(br#"{"jsonrpc":"2.0","id":3,"result":{}}"#), Ok(Message::Response));
    }

    #[test]
    fn the_era_follows_the_markers() {
        let legacy = Message::Request { id: json!(1), method: "tools/list".into(), params: Map::new() };
        assert_eq!(select(&h(&[]), &legacy), Ok(Era::Legacy));
        assert_eq!(select(&h(&[("mcp-protocol-version", "2025-06-18")]), &legacy), Ok(Era::Legacy));
        assert_eq!(select(&h(&[("mcp-protocol-version", "2025-11-25")]), &legacy), Ok(Era::Legacy));
        assert_eq!(code(select(&h(&[("mcp-protocol-version", "1999-01-01")]), &legacy)), INVALID_REQUEST);
        assert_eq!(select(&h(&[("mcp-protocol-version", "2026-07-28")]), &legacy), Ok(Era::Modern));
        assert_eq!(select(&h(&[]), &modern("tools/list", json!({}))), Ok(Era::Modern));
        let discover = Message::Request { id: json!(1), method: "server/discover".into(), params: Map::new() };
        assert_eq!(select(&h(&[]), &discover), Ok(Era::Modern));
    }

    #[test]
    fn modern_requests_need_meta_and_matching_headers() {
        let ok = [("mcp-protocol-version", "2026-07-28"), ("mcp-method", "tools/list")];
        assert_eq!(check_modern(&h(&ok), &modern("tools/list", json!({}))), Ok(()));

        // Missing metadata.
        let bare = Message::Request { id: json!(1), method: "tools/list".into(), params: Map::new() };
        assert_eq!(code(check_modern(&h(&ok), &bare)), INVALID_PARAMS);
        let mut no_caps = Map::new();
        no_caps.insert("_meta".into(), json!({ META_VERSION: "2026-07-28" }));
        let m = Message::Request { id: json!(1), method: "tools/list".into(), params: no_caps };
        assert_eq!(code(check_modern(&h(&ok), &m)), INVALID_PARAMS);
        let mut bad_info = Map::new();
        bad_info.insert(
            "_meta".into(),
            json!({ META_VERSION: "2026-07-28", META_CAPABILITIES: {}, META_CLIENT_INFO: { "name": 1 } }),
        );
        let m = Message::Request { id: json!(1), method: "tools/list".into(), params: bad_info };
        assert_eq!(code(check_modern(&h(&ok), &m)), INVALID_PARAMS);

        // Header problems.
        let list = modern("tools/list", json!({}));
        assert_eq!(code(check_modern(&h(&[("mcp-method", "tools/list")]), &list)), HEADER_MISMATCH);
        assert_eq!(
            code(check_modern(&h(&[("mcp-protocol-version", "2026-07-28"), ("mcp-method", "tools/call")]), &list)),
            HEADER_MISMATCH
        );
        assert_eq!(
            code(check_modern(&h(&[("mcp-protocol-version", "2026-07-28"), ("mcp-method", "TOOLS/LIST")]), &list)),
            HEADER_MISMATCH,
            "values are case-sensitive"
        );
        let twice = [("mcp-protocol-version", MODERN_VERSIONS[0]), ("mcp-method", "tools/list"), ("mcp-method", "x")];
        assert_eq!(code(check_modern(&h(&twice), &list)), HEADER_MISMATCH, "repeated header");
        assert_eq!(
            check_modern(&h(&[("MCP-PROTOCOL-VERSION", "2026-07-28"), ("MCP-METHOD", "tools/list")]), &list),
            Ok(()),
            "names are case-insensitive"
        );

        // Unsupported version: names what is supported.
        let mut future = Map::new();
        future.insert("_meta".into(), json!({ META_VERSION: "2099-01-01", META_CAPABILITIES: {} }));
        let m = Message::Request { id: json!(9), method: "tools/list".into(), params: future };
        let f = check_modern(&h(&[("mcp-protocol-version", "2099-01-01"), ("mcp-method", "tools/list")]), &m)
            .err()
            .unwrap_or_else(|| unreachable!());
        assert_eq!((f.code, f.status, f.id.clone()), (UNSUPPORTED_PROTOCOL_VERSION, StatusCode::BAD_REQUEST, json!(9)));
        assert_eq!(f.data, Some(json!({ "supported": ["2026-07-28"], "requested": "2099-01-01" })));

        // A legacy revision inside modern metadata is not a modern request.
        let mut old = Map::new();
        old.insert("_meta".into(), json!({ META_VERSION: "2025-06-18", META_CAPABILITIES: {} }));
        let m = Message::Request { id: json!(1), method: "tools/list".into(), params: old };
        assert_eq!(
            code(check_modern(&h(&[("mcp-protocol-version", "2025-06-18"), ("mcp-method", "tools/list")]), &m)),
            UNSUPPORTED_PROTOCOL_VERSION
        );
    }

    #[test]
    fn tool_names_are_mirrored_and_may_be_encoded() {
        let call = modern("tools/call", json!({ "name": "forge_list_nodes" }));
        let base = [("mcp-protocol-version", "2026-07-28"), ("mcp-method", "tools/call")];
        let with = |name: &str| {
            let mut v: Vec<(&str, &str)> = base.to_vec();
            v.push(("mcp-name", name));
            h(&v)
        };

        assert_eq!(check_modern(&with("forge_list_nodes"), &call), Ok(()));
        assert_eq!(check_modern(&with("=?base64?Zm9yZ2VfbGlzdF9ub2Rlcw==?="), &call), Ok(()));
        assert_eq!(code(check_modern(&h(&base), &call)), HEADER_MISMATCH, "missing");
        assert_eq!(code(check_modern(&with("forge_get_node"), &call)), HEADER_MISMATCH);
        assert_eq!(code(check_modern(&with("=?base64?!!!?="), &call)), HEADER_MISMATCH, "bad sentinel");
        assert_eq!(code(check_modern(&with("=?base64?/w==?="), &call)), HEADER_MISMATCH, "not UTF-8");
    }

    #[test]
    fn media_types_are_negotiated() {
        assert_eq!(check_media(&h(&[])), Ok(()));
        assert_eq!(check_media(&h(&[("content-type", "application/json; charset=utf-8")])), Ok(()));
        assert_eq!(check_media(&h(&[("content-type", "text/plain")])), Err(StatusCode::UNSUPPORTED_MEDIA_TYPE));
        assert_eq!(check_media(&h(&[("accept", "application/json, text/event-stream")])), Ok(()));
        assert_eq!(check_media(&h(&[("accept", "*/*")])), Ok(()));
        assert_eq!(check_media(&h(&[("accept", "text/event-stream")])), Err(StatusCode::NOT_ACCEPTABLE));
        assert_eq!(
            check_media(&h(&[("accept", "application/json;q=0, text/event-stream")])),
            Err(StatusCode::NOT_ACCEPTABLE)
        );
    }
}
