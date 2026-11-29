//! OpenTelemetry logs over OTLP/HTTP in protobuf encoding: the subset of
//! `opentelemetry/proto/collector/logs/v1` Forge reads, hand-written with
//! `prost` (field numbers from the official schema). A request is turned
//! into the OTLP/JSON form, so one parser
//! (`forge_core::log_formats::parse_otlp_json`) reads both encodings.

use std::fmt::Write as _;

use prost::Message;
use serde_json::{Map, Value, json};

/// `ExportLogsServiceRequest`.
#[derive(Clone, PartialEq, Message)]
pub struct ExportLogsServiceRequest {
    #[prost(message, repeated, tag = "1")]
    pub resource_logs: Vec<ResourceLogs>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ResourceLogs {
    #[prost(message, optional, tag = "1")]
    pub resource: Option<Resource>,
    #[prost(message, repeated, tag = "2")]
    pub scope_logs: Vec<ScopeLogs>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Resource {
    #[prost(message, repeated, tag = "1")]
    pub attributes: Vec<KeyValue>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ScopeLogs {
    #[prost(message, optional, tag = "1")]
    pub scope: Option<InstrumentationScope>,
    #[prost(message, repeated, tag = "2")]
    pub log_records: Vec<LogRecord>,
}

#[derive(Clone, PartialEq, Message)]
pub struct InstrumentationScope {
    #[prost(string, tag = "1")]
    pub name: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct LogRecord {
    #[prost(fixed64, tag = "1")]
    pub time_unix_nano: u64,
    #[prost(fixed64, tag = "11")]
    pub observed_time_unix_nano: u64,
    #[prost(int32, tag = "2")]
    pub severity_number: i32,
    #[prost(string, tag = "3")]
    pub severity_text: String,
    #[prost(message, optional, tag = "5")]
    pub body: Option<AnyValue>,
    #[prost(message, repeated, tag = "6")]
    pub attributes: Vec<KeyValue>,
    #[prost(bytes = "vec", tag = "9")]
    pub trace_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub span_id: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct KeyValue {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(message, optional, tag = "2")]
    pub value: Option<AnyValue>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AnyValue {
    #[prost(oneof = "any_value::Value", tags = "1, 2, 3, 4, 5, 6, 7")]
    pub value: Option<any_value::Value>,
}

pub mod any_value {
    #[derive(Clone, PartialEq, prost::Oneof)]
    pub enum Value {
        #[prost(string, tag = "1")]
        StringValue(String),
        #[prost(bool, tag = "2")]
        BoolValue(bool),
        #[prost(int64, tag = "3")]
        IntValue(i64),
        #[prost(double, tag = "4")]
        DoubleValue(f64),
        #[prost(message, tag = "5")]
        ArrayValue(super::ArrayValue),
        #[prost(message, tag = "6")]
        KvlistValue(super::KeyValueList),
        #[prost(bytes = "vec", tag = "7")]
        BytesValue(Vec<u8>),
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct ArrayValue {
    #[prost(message, repeated, tag = "1")]
    pub values: Vec<AnyValue>,
}

#[derive(Clone, PartialEq, Message)]
pub struct KeyValueList {
    #[prost(message, repeated, tag = "1")]
    pub values: Vec<KeyValue>,
}

/// Why an ingest body could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BodyError {
    #[error("the body is larger than {0} bytes once decompressed")]
    TooLarge(usize),
    #[error("the body is not valid gzip")]
    BadGzip,
    #[error("content encoding `{0}` is not supported (use gzip or none)")]
    Encoding(String),
    #[error("the body is not UTF-8")]
    NotText,
    #[error("the body is not an OTLP logs request: {0}")]
    BadProtobuf(String),
    #[error("protobuf bodies are accepted only on /v1/logs; send JSON here")]
    ProtobufElsewhere,
    /// More records, attributes and values than one request may carry.
    #[error("the OTLP request has more than {0} records, attributes and values; send smaller batches")]
    TooComplex(usize),
}

/// Largest protobuf OTLP request read (decompressed). Decoding builds a
/// structure several times the wire size, so this is kept well below the
/// general ingest limit.
pub const MAX_PROTOBUF_BYTES: usize = 1024 * 1024;
/// Most records, attributes and values one protobuf request may convert.
pub const MAX_NODES: usize = 100_000;

/// An ingest request's body as text: gunzipped (`Content-Encoding: gzip`,
/// at most `max` bytes out), and an OTLP protobuf request (`otlp`, with
/// `Content-Type: application/x-protobuf`) turned into OTLP/JSON.
///
/// # Errors
/// See [`BodyError`].
pub fn ingest_text(
    otlp: bool,
    content_type: Option<&str>,
    content_encoding: Option<&str>,
    bytes: &[u8],
    max: usize,
) -> Result<String, BodyError> {
    use std::io::Read as _;

    let raw = match content_encoding.map(str::trim).filter(|e| !e.is_empty() && *e != "identity") {
        None => bytes.to_vec(),
        Some(e) if e.eq_ignore_ascii_case("gzip") => {
            let mut out = Vec::new();
            let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
            flate2::read::GzDecoder::new(bytes).take(limit).read_to_end(&mut out).map_err(|_| BodyError::BadGzip)?;

            if out.len() > max {
                return Err(BodyError::TooLarge(max));
            }

            out
        }
        Some(e) => return Err(BodyError::Encoding(e.to_owned())),
    };

    let protobuf = content_type.is_some_and(|c| c.trim_start().starts_with("application/x-protobuf"));

    match (protobuf, otlp) {
        (true, true) if raw.len() > MAX_PROTOBUF_BYTES => Err(BodyError::TooLarge(MAX_PROTOBUF_BYTES)),
        (true, true) => logs_to_json(&raw),
        (true, false) => Err(BodyError::ProtobufElsewhere),
        (false, _) => String::from_utf8(raw).map_err(|_| BodyError::NotText),
    }
}

/// Counts what a conversion builds; stops at [`MAX_NODES`].
struct Budget(usize);

impl Budget {
    fn take(&mut self, n: usize) -> Result<(), BodyError> {
        self.0 = self.0.saturating_add(n);

        if self.0 > MAX_NODES { Err(BodyError::TooComplex(MAX_NODES)) } else { Ok(()) }
    }
}

/// Decodes a protobuf OTLP logs request into its OTLP/JSON form, within
/// [`MAX_NODES`] records, attributes and values.
///
/// # Errors
/// When the bytes are not such a request, or it is too large.
pub fn logs_to_json(bytes: &[u8]) -> Result<String, BodyError> {
    let req = ExportLogsServiceRequest::decode(bytes).map_err(|e| BodyError::BadProtobuf(e.to_string()))?;
    let mut budget = Budget(0);
    let mut resource_logs = Vec::with_capacity(req.resource_logs.len().min(1024));

    for rl in &req.resource_logs {
        budget.take(1)?;
        let mut scope_logs = Vec::new();

        for sl in &rl.scope_logs {
            budget.take(1)?;
            let mut records = Vec::new();

            for r in &sl.log_records {
                records.push(record(r, &mut budget)?);
            }

            scope_logs.push(json!({
                "scope": { "name": sl.scope.as_ref().map(|s| s.name.clone()).unwrap_or_default() },
                "logRecords": records,
            }));
        }

        let attrs = attributes(rl.resource.as_ref().map_or(&[][..], |r| &r.attributes), &mut budget)?;
        resource_logs.push(json!({ "resource": { "attributes": attrs }, "scopeLogs": scope_logs }));
    }

    Ok(json!({ "resourceLogs": resource_logs }).to_string())
}

fn record(r: &LogRecord, budget: &mut Budget) -> Result<Value, BodyError> {
    budget.take(1)?;
    let mut o = Map::new();
    o.insert("timeUnixNano".into(), Value::String(r.time_unix_nano.to_string()));
    o.insert("observedTimeUnixNano".into(), Value::String(r.observed_time_unix_nano.to_string()));
    o.insert("severityNumber".into(), Value::from(r.severity_number));
    o.insert("severityText".into(), Value::String(r.severity_text.clone()));
    o.insert("body".into(), r.body.as_ref().map_or(Ok(Value::Null), |b| any_value(b, budget))?);
    o.insert("attributes".into(), attributes(&r.attributes, budget)?);
    o.insert("traceId".into(), Value::String(hex(&r.trace_id)));
    o.insert("spanId".into(), Value::String(hex(&r.span_id)));

    Ok(Value::Object(o))
}

fn attributes(kvs: &[KeyValue], budget: &mut Budget) -> Result<Value, BodyError> {
    budget.take(kvs.len())?;
    let mut out = Vec::with_capacity(kvs.len());

    for kv in kvs {
        let value = kv.value.as_ref().map_or(Ok(Value::Null), |v| any_value(v, budget))?;
        out.push(json!({ "key": kv.key, "value": value }));
    }

    Ok(Value::Array(out))
}

/// An `AnyValue` in OTLP/JSON form (`{"stringValue": …}`, …). Bytes are
/// written as hex.
fn any_value(v: &AnyValue, budget: &mut Budget) -> Result<Value, BodyError> {
    use any_value::Value as V;

    budget.take(1)?;

    Ok(match &v.value {
        Some(V::StringValue(s)) => json!({ "stringValue": s }),
        Some(V::BoolValue(b)) => json!({ "boolValue": b }),
        Some(V::IntValue(i)) => json!({ "intValue": i.to_string() }),
        Some(V::DoubleValue(d)) => json!({ "doubleValue": d }),
        Some(V::ArrayValue(a)) => {
            let mut values = Vec::with_capacity(a.values.len().min(MAX_NODES));

            for x in &a.values {
                values.push(any_value(x, budget)?);
            }

            json!({ "arrayValue": { "values": values } })
        }
        Some(V::KvlistValue(l)) => json!({ "kvlistValue": { "values": attributes(&l.values, budget)? } }),
        Some(V::BytesValue(b)) => json!({ "bytesValue": hex(b) }),
        None => Value::Null,
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::with_capacity(b.len() * 2), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: tests
mod tests {
    use super::*;

    fn s(v: &str) -> Option<AnyValue> {
        Some(AnyValue { value: Some(any_value::Value::StringValue(v.into())) })
    }

    #[test]
    fn a_protobuf_request_becomes_otlp_json() {
        let req = ExportLogsServiceRequest {
            resource_logs: vec![ResourceLogs {
                resource: Some(Resource { attributes: vec![KeyValue { key: "service.name".into(), value: s("api") }] }),
                scope_logs: vec![ScopeLogs {
                    scope: Some(InstrumentationScope { name: "Orders".into() }),
                    log_records: vec![LogRecord {
                        time_unix_nano: 1_700_000_000_123_000_000,
                        observed_time_unix_nano: 0,
                        severity_number: 17,
                        severity_text: "Error".into(),
                        body: s("order failed"),
                        attributes: vec![KeyValue {
                            key: "order.id".into(),
                            value: Some(AnyValue { value: Some(any_value::Value::IntValue(7)) }),
                        }],
                        trace_id: vec![0x5b, 0x8e],
                        span_id: vec![],
                    }],
                }],
            }],
        };
        let json: Value = serde_json::from_str(&logs_to_json(&req.encode_to_vec()).unwrap()).unwrap();
        let rec = &json["resourceLogs"][0]["scopeLogs"][0]["logRecords"][0];

        assert_eq!(rec["timeUnixNano"], "1700000000123000000");
        assert_eq!(rec["severityNumber"], 17);
        assert_eq!(rec["body"]["stringValue"], "order failed");
        assert_eq!(rec["attributes"][0]["value"]["intValue"], "7");
        assert_eq!(rec["traceId"], "5b8e");
        assert_eq!(json["resourceLogs"][0]["resource"]["attributes"][0]["key"], "service.name");
        assert!(logs_to_json(&[0xff, 0xff, 0xff]).is_err());

        // Security review: empty records are 2 bytes each on the wire, so a
        // big body is refused by size, and many records by the budget.
        let many = ExportLogsServiceRequest {
            resource_logs: vec![ResourceLogs {
                resource: None,
                scope_logs: vec![ScopeLogs { scope: None, log_records: vec![LogRecord::default(); MAX_NODES + 1] }],
            }],
        };
        assert_eq!(logs_to_json(&many.encode_to_vec()), Err(BodyError::TooComplex(MAX_NODES)));
        let big = vec![0u8; MAX_PROTOBUF_BYTES + 1];
        assert_eq!(
            ingest_text(true, Some("application/x-protobuf"), None, &big, 16 << 20),
            Err(BodyError::TooLarge(MAX_PROTOBUF_BYTES))
        );

        // Gzipped protobuf, as OTel exporters send with compression on.
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &req.encode_to_vec()).unwrap();
        let packed = gz.finish().unwrap();
        let text = ingest_text(true, Some("application/x-protobuf"), Some("gzip"), &packed, 1 << 20).unwrap();
        assert!(text.contains("order failed"));
        assert_eq!(
            ingest_text(true, Some("application/x-protobuf"), Some("gzip"), &packed, 10),
            Err(BodyError::TooLarge(10))
        );
        assert_eq!(
            ingest_text(false, Some("application/x-protobuf"), None, b"x", 10),
            Err(BodyError::ProtobufElsewhere)
        );
        assert_eq!(ingest_text(false, None, Some("br"), b"x", 10), Err(BodyError::Encoding("br".into())));
        assert_eq!(ingest_text(false, Some("application/json"), None, b"{}", 10).unwrap(), "{}");
    }
}
