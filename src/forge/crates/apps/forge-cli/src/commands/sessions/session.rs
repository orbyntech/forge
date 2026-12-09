//! What a terminal and an exec share: the login, the server's precheck and the status frame.

use serde_json::Value;

use crate::api::Api;
use crate::error::Result;
use crate::support::lookup::enc;

/// The login to use: `--login`, else the node's first saved login, else `root`.
pub(super) async fn pick_login(api: &mut Api, node_id: &str, login: Option<String>) -> Result<String> {
    if let Some(l) = login {
        return Ok(l);
    }

    let v = api.get(&format!("/api/v1/servers/{node_id}/logins")).await.unwrap_or(Value::Null);

    Ok(v["logins"].as_array().and_then(|a| a.first()).and_then(Value::as_str).unwrap_or("root").to_owned())
}

/// Runs the server's checks first as plain JSON: errors (MFA step-up,
/// permissions, no SSH endpoint) come back readable, and the CLI's step-up
/// prompt runs here, before the WebSocket.
pub(super) async fn precheck(api: &mut Api, node_id: &str, login: &str) -> Result<()> {
    api.get(&format!("/api/v1/servers/{node_id}/terminal/check?login={}", enc(login))).await.map(|_| ())
}

pub(super) fn status_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}
