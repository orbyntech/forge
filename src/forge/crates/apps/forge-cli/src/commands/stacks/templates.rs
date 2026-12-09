//! `forge stacks templates`: compose app templates.

use clap::Subcommand;
use serde_json::json;

use crate::Global;
use crate::error::Result;
use crate::out::Col;
use crate::support::lookup::node_id;
use crate::{connect, target};

use crate::support::container::{pairs, show};

#[derive(Subcommand, Debug)]
pub enum TemplatesCmd {
    /// Compose app templates and their variables.
    Templates,
    /// Create a compose stack from a template.
    FromTemplate {
        /// Template id (see `forge stacks templates`).
        template: String,
        /// Name of the new stack.
        name: String,
        /// Environment (id or name).
        #[arg(long)]
        environment: String,
        /// Node it runs on (id, host name or name).
        #[arg(long)]
        node: String,
        /// A variable (`KEY=VALUE`, repeat). Empty secrets are generated.
        #[arg(long = "set", value_name = "KEY=VALUE")]
        values: Vec<String>,
    },
}

const TEMPLATE_COLS: &[Col] =
    &[("ID", "/id"), ("TITLE", "/title"), ("CATEGORY", "/category"), ("DESCRIPTION", "/description")];

pub async fn templates(g: &Global, cmd: TemplatesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        TemplatesCmd::Templates => {
            let v = api.get("/api/v1/stack-templates").await?;
            show(g, &v, Some(TEMPLATE_COLS))
        }
        TemplatesCmd::FromTemplate { template, name, environment, node, values } => {
            let env = crate::support::resolve::resolve_environment(&mut api, &environment).await?;
            let server = node_id(&mut api, &node).await?;
            let body = json!({
                "template": template, "name": name, "environment_id": env,
                "server_id": server, "values": pairs(&values, "--set")?,
            });
            show(g, &api.post("/api/v1/stacks/from-template", &body).await?, None)
        }
    }
}
