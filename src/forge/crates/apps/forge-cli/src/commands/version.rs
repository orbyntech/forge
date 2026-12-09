//! `forge version` and `forge capabilities`: the client and server versions, and the server's capabilities.

use serde_json::json;

use crate::api::Api;
use crate::error::{Exit, Result};
use crate::out::Format;
use crate::support::show;
use crate::{Global, connect, target};

pub async fn simple_get(g: &Global, path: &str) -> Result<()> {
    let t = target(g)?;
    let mut api = match connect(g, &t).await {
        Ok(a) => a,
        // Public endpoints work without signing in.
        Err(e) if e.exit == Exit::Auth => Api::anonymous(t.server.clone(), t.ca_file.as_deref())?,
        Err(e) => return Err(e),
    };

    let v = api.get(path).await?;

    show(g, &v, None)
}

pub async fn version(g: &Global) -> Result<()> {
    let client = json!({ "version": crate::VERSION });

    let server = match target(g) {
        Ok(t) => Api::anonymous(t.server.clone(), t.ca_file.as_deref())?.get("/api/version").await.ok(),
        Err(_) => None,
    };

    let v = json!({ "client": client, "server": server });

    if g.output == Format::Table {
        crate::outln!("client  {}", crate::VERSION);

        match &server {
            Some(s) => crate::outln!(
                "server  {} (build {})",
                s["version"].as_str().unwrap_or("?"),
                s["build"].as_str().unwrap_or("?")
            ),
            None => crate::outln!("server  (not connected)"),
        }

        return Ok(());
    }

    show(g, &v, None)
}
