//! Turning a tool call into an API request and its response into text.

use axum::body::Body;
use axum::http::{HeaderValue, Method, Request, StatusCode, header};
use base64::Engine as _;
use forge_core::model::AgentConnection;
use serde_json::{Map, Value};

use crate::auth::McpDispatch;

use super::*;

/// An HTTP error as a sentence the agent can act on.
pub(crate) fn explain(status: StatusCode, v: &Value) -> String {
    let code = v.get("title").and_then(Value::as_str).unwrap_or("");

    // Extractor rejections (bad JSON, bad ids) answer with plain text.
    let detail = v.get("detail").and_then(Value::as_str).or_else(|| v.as_str()).unwrap_or("");
    let detail: String = detail.chars().take(500).collect();

    match (status, code) {
        (_, "step_up_required" | "mfa_required") => {
            "this action needs multi-factor authentication; a person must do it in the Forge console".into()
        }
        (StatusCode::FORBIDDEN, _) => format!("not allowed: {detail}"),
        (StatusCode::NOT_FOUND, _) => format!("not found: {detail}"),
        _ => format!("failed ({}): {}", status.as_u16(), if detail.is_empty() { code } else { detail.as_str() }),
    }
}

/// Turns `*_b64` fields that hold UTF-8 into `*_text`, for the model.
pub(crate) fn decode_text(v: &mut Value) {
    let Some(m) = v.as_object_mut() else { return };
    let keys: Vec<String> = m.keys().filter(|k| k.ends_with("_b64")).cloned().collect();

    for k in keys {
        let Some(s) = m.get(&k).and_then(Value::as_str) else { continue };
        let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(s) else { continue };
        if let Ok(text) = String::from_utf8(raw) {
            m.remove(&k);
            m.insert(format!("{}_text", k.trim_end_matches("_b64")), Value::String(text));
        }
    }
}

/// Validates a tool's arguments into the method, URI (under `/api/v1`)
/// and JSON body of its REST request.
pub(crate) fn plan_request(t: &Tool, args: &Value) -> Result<(Method, String, Option<Value>), String> {
    let empty = Map::new();

    let args = match args {
        Value::Object(m) => m,
        Value::Null => &empty,
        _ => return Err("arguments must be an object".into()),
    };

    for k in args.keys() {
        if !t.args.iter().any(|a| a.name == k) {
            return Err(format!("unknown argument `{k}`"));
        }
    }

    let mut path = t.route.to_owned();
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    let mut has_query = false;
    let mut body = Map::new();

    for a in t.args {
        let v = args.get(a.name);
        if a.required && v.is_none_or(Value::is_null) {
            return Err(format!("missing argument `{}`", a.name));
        }

        let Some(v) = v.filter(|v| !v.is_null()) else { continue };

        let ok = match a.ty {
            "string" => v.is_string(),
            "integer" => v.is_i64() || v.is_u64(),
            "boolean" => v.is_boolean(),
            "array" => v.as_array().is_some_and(|x| x.iter().all(Value::is_string)),
            _ => v.is_object(),
        };

        if !ok {
            return Err(format!("`{}` must be a {}", a.name, a.ty));
        }

        if let Some(values) = allowed_values(t.name, a.name)
            && !v.as_str().is_some_and(|s| values.contains(&s))
        {
            return Err(format!("`{}` must be one of: {}", a.name, values.join(", ")));
        }

        if a.name == "root" && v.as_str().is_some_and(|r| r.trim().is_empty() || r.trim() == NODE_ROOT) {
            return Err("agents cannot use the whole-node root: pick an approved folder or a container from \
                        forge_file_roots"
                .into());
        }

        match a.loc {
            Loc::Path(p) => {
                let s = v.as_str().unwrap_or("");
                if s.is_empty()
                    || s.len() > 128
                    || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return Err(format!("`{}` is not a valid id", a.name));
                }

                path = path.replace(&format!("{{{p}}}"), s);
            }
            Loc::Query => {
                let s = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };

                query.append_pair(a.name, &s);
                has_query = true;
            }
            Loc::Body => {
                body.insert(a.name.into(), v.clone());
            }
        }
    }

    let uri = if has_query { format!("{path}?{}", query.finish()) } else { path };
    let method = Method::from_bytes(t.method.as_bytes()).map_err(|_| "bad method".to_string())?;
    let body = (method != Method::GET).then_some(Value::Object(body));

    Ok((method, uri, body))
}

/// Builds the REST request for a tool call from scratch: only the
/// connector's own token and the in-process marker; nothing from the
/// incoming request is copied.
pub(crate) fn build_request(t: &Tool, args: &Value, token: &str, c: &AgentConnection) -> Result<Request<Body>, String> {
    let (method, uri, body) = plan_request(t, args)?;
    let has_body = body.is_some();
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(match &body {
            Some(b) => Body::from(serde_json::to_vec(b).unwrap_or_default()),
            None => Body::empty(),
        })
        .map_err(|e| e.to_string())?;

    if has_body {
        req.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    }

    req.extensions_mut().insert(McpDispatch { connection_id: c.id.clone() });

    Ok(req)
}
