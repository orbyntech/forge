//! Request bodies from files or stdin, checked against the server's schema, and secrets from stdin.

use std::io::{IsTerminal, Read as _};

use serde_json::Value;

use crate::api::Api;
use crate::error::{CliError, Result};

/// A JSON document from `@file.json`, `@-` (stdin) or inline text.
pub(crate) fn read_json(spec: &str) -> Result<Value> {
    let text = match spec {
        "@-" => std::io::read_to_string(std::io::stdin())?,
        s if s.starts_with('@') => {
            std::fs::read_to_string(&s[1..]).map_err(|e| CliError::usage(format!("{}: {e}", &s[1..])))?
        }
        s => std::fs::read_to_string(s).map_err(|e| CliError::usage(format!("{s}: {e}")))?,
    };

    serde_json::from_str(&text).map_err(|e| CliError::usage(format!("{spec} is not valid JSON: {e}")))
}

/// Reads `--file` and checks it against the server's own schema for
/// `method path` before anything is sent (D-077). A server without the
/// schema, or an untyped operation, is not checked.
pub(crate) async fn file_body(api: &mut Api, method: &str, path: &str, file: &str) -> Result<Value> {
    let body = read_json(file)?;
    check_body(api, method, path, &body).await?;

    Ok(body)
}

/// Checks `body` against the server's schema for `method path` (D-077), so a
/// body built from flags fails as early and as precisely as one from a file.
pub(crate) async fn check_body(api: &mut Api, method: &str, path: &str, body: &Value) -> Result<()> {
    if let Ok(doc) = api.get("/api/openapi.json").await {
        crate::schemacheck::validate(&doc, method, path, body)?;
    }

    Ok(())
}

/// A secret from stdin (never from a flag, so it stays out of shell history
/// and process lists). One trailing newline is dropped.
pub(crate) fn secret_from_stdin(what: &str) -> Result<String> {
    if std::io::stdin().is_terminal() {
        return Err(CliError::usage(format!(
            "pipe the {what} on stdin (it is never taken from a flag), e.g. `… --password-stdin < file`"
        )));
    }

    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    let s = s.strip_suffix('\n').map(|t| t.strip_suffix('\r').unwrap_or(t)).unwrap_or(&s).to_owned();
    if s.is_empty() {
        return Err(CliError::usage(format!("the {what} on stdin is empty")));
    }

    Ok(s)
}
