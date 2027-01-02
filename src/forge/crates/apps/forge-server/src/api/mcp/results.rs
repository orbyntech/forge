//! MCP result values built from typed parts.

use serde_json::{Map, Value};

/// An empty result object (`ping`).
pub(crate) fn empty() -> Value {
    Value::Object(Map::new())
}

/// `{ "<key>": [items] }`: a list result such as `tools/list`.
pub(crate) fn listed(key: &str, items: Vec<Value>) -> Value {
    let mut m = Map::new();
    m.insert(key.to_owned(), Value::Array(items));

    Value::Object(m)
}

/// A tool result with one text item, optionally structured content and the
/// `isError` flag.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextResult {
    pub text: String,
    pub structured: Option<Value>,
    pub is_error: bool,
}

impl TextResult {
    /// A result the agent reads as data.
    pub(crate) fn ok(text: impl Into<String>) -> Self {
        Self { text: text.into(), structured: None, is_error: false }
    }

    /// A failure the agent can read and act on.
    pub(crate) fn error(text: impl Into<String>) -> Self {
        Self { text: text.into(), structured: None, is_error: true }
    }

    /// Adds `structuredContent`.
    pub(crate) fn with_structured(mut self, v: Value) -> Self {
        self.structured = Some(v);

        self
    }

    /// The MCP `CallToolResult` object.
    pub(crate) fn into_value(self) -> Value {
        let mut item = Map::new();
        item.insert("type".into(), Value::from("text"));
        item.insert("text".into(), Value::String(self.text));

        let mut m = Map::new();
        m.insert("content".into(), Value::Array(vec![Value::Object(item)]));

        if let Some(s) = self.structured {
            m.insert("structuredContent".into(), s);
        }

        if self.is_error {
            m.insert("isError".into(), Value::Bool(true));
        }

        Value::Object(m)
    }
}

/// Why a change failed although its REST call answered: an instance action
/// waits for its job and says in the body how it ended.
pub(crate) fn failed_inside(tool: &str, v: &Value) -> Option<String> {
    if tool != "forge_service_instance_action" || v.get("status").and_then(Value::as_str) != Some("failed") {
        return None;
    }

    let why = v.get("error").and_then(Value::as_str).unwrap_or("the job failed without an error message");
    let job = v.get("job_id").and_then(Value::as_str).map(|j| format!(" (job {j})"));

    Some(forge_agents::redact::redact_text(&format!("the action failed: {why}{}", job.as_deref().unwrap_or(""))))
}
