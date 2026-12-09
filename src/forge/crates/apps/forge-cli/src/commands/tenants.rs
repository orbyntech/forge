//! `forge tenants`.

use clap::Subcommand;
use forge_api_types::tenancy::CreateNamed;
use serde_json::Value;

use crate::error::Result;
use crate::{Global, connect, target};

use crate::support::lookup::*;

/// The body of `POST /api/v1/tenants`.
pub(super) fn tenant_body(name: String) -> Result<Value> {
    Ok(serde_json::to_value(CreateNamed { name })?)
}

#[derive(Subcommand, Debug)]
pub enum TenantsCmd {
    /// Tenants in the workspace.
    List,
    /// Create a tenant.
    Create { name: String },
}

pub async fn tenants(g: &Global, cmd: TenantsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        TenantsCmd::List => {
            let v = api.get("/api/v1/tenants").await?;
            show(g, &v, Some(&[("ID", "/id"), ("NAME", "/name"), ("CREATED", "/created_at")]))
        }
        TenantsCmd::Create { name } => {
            let v = api.post("/api/v1/tenants", &tenant_body(name)?).await?;
            show(g, &v, None)
        }
    }
}
