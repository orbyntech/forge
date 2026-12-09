//! `forge webhooks`: deploy webhooks and their deliveries.

use clap::{Args, Subcommand, ValueEnum};
use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::Col;
use crate::support::confirm;
use crate::support::lookup::enc;
use crate::{connect, target};

use crate::support::container::{by_name, show};

#[derive(ValueEnum, Serialize, Debug, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
pub enum Signature {
    /// The secret URL alone (the tag cannot be changed).
    #[default]
    None,
    /// `X-Hub-Signature-256`.
    Github,
    /// `X-Gitlab-Token`.
    Gitlab,
    /// Forge's timestamped HMAC (`X-Forge-Signature`).
    Forge,
}

#[derive(Args, Debug)]
pub struct WebhookFlags {
    /// Redeploy this service (id or name) …
    #[arg(long, group = "target", required = true)]
    pub service: Option<String>,
    /// … or this compose stack (id).
    #[arg(long, group = "target")]
    pub stack: Option<String>,
    #[arg(long, value_enum, default_value = "none")]
    pub signature: Signature,
    /// Tags a delivery may deploy (`v*`); needs a signature.
    #[arg(long)]
    pub tag_pattern: Option<String>,
    /// Create or keep it disabled.
    #[arg(long)]
    pub disabled: bool,
}

#[derive(Subcommand, Debug)]
pub enum WebhooksCmd {
    /// Deploy webhooks of the workspace.
    List,
    /// Create one; its URL and signing secret are printed once.
    Create {
        #[command(flatten)]
        name: WebhookName,
        #[command(flatten)]
        flags: WebhookFlags,
    },
    /// Change a webhook's name, target, signature or tag pattern.
    Update {
        webhook: String,
        #[command(flatten)]
        name: WebhookName,
        #[command(flatten)]
        flags: WebhookFlags,
    },
    /// Delete a webhook; its URL stops working.
    Delete {
        webhook: String,
        #[arg(long)]
        yes: bool,
    },
    /// New URL and secret; the old ones stop working at once.
    Rotate {
        webhook: String,
        #[arg(long)]
        yes: bool,
    },
    /// Recent deliveries and their outcome.
    Deliveries { webhook: String },
}

/// A webhook's name, as a positional argument or `--name` (like the other
/// create commands).
#[derive(Args, Debug)]
pub struct WebhookName {
    /// The webhook's name.
    #[arg(value_name = "NAME", required_unless_present = "name_flag")]
    name: Option<String>,
    /// The webhook's name (instead of the positional NAME).
    #[arg(long = "name", id = "name_flag", value_name = "NAME", conflicts_with = "name")]
    flag: Option<String>,
}

impl WebhookName {
    fn get(self) -> String {
        self.flag.or(self.name).unwrap_or_default()
    }
}

const WEBHOOK_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("TARGET", "/target/kind"),
    ("SIGNATURE", "/signature"),
    ("TAGS", "/tag_pattern"),
    ("ENABLED", "/enabled"),
    ("URL", "/token_hint"),
];
const DELIVERY_COLS: &[Col] = &[
    ("AT", "/at"),
    ("OUTCOME", "/outcome"),
    ("TAG", "/tag"),
    ("SOURCE", "/source_ip"),
    ("REASON", "/reason"),
    ("JOB", "/job_id"),
];

async fn webhook_body(api: &mut Api, name: String, f: WebhookFlags) -> Result<Value> {
    let target = match (f.service, f.stack) {
        (Some(s), _) => {
            let app = crate::support::resolve::resolve_app(api, &s, None).await?;
            json!({"kind": "service", "id": app["id"]})
        }
        (None, Some(s)) => json!({"kind": "stack", "id": s}),
        (None, None) => return Err(CliError::usage("give --service or --stack")),
    };

    Ok(json!({
        "name": name, "target": target, "signature": f.signature,
        "tag_pattern": f.tag_pattern, "enabled": !f.disabled,
    }))
}

pub async fn webhooks(g: &Global, cmd: WebhooksCmd) -> Result<()> {
    const PATH: &str = "/api/v1/webhooks";
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let api = &mut api;

    match cmd {
        WebhooksCmd::List => show(g, &api.get(PATH).await?, Some(WEBHOOK_COLS)),
        WebhooksCmd::Create { name, flags } => {
            let b = webhook_body(api, name.get(), flags).await?;
            let v = api.post(PATH, &b).await?;
            crate::history::capture::sensitive();

            if !g.output.is_machine() {
                crate::errln!("The URL and secret are shown only now: store them in your CI's secrets.");
            }

            show(g, &v, None)
        }
        WebhooksCmd::Update { webhook, name, flags } => {
            let id = by_name(api, PATH, "webhook", &webhook).await?;
            let b = webhook_body(api, name.get(), flags).await?;
            show(g, &api.call(Method::PUT, &format!("{PATH}/{}", enc(&id)), Some(&b)).await?, None)
        }
        WebhooksCmd::Delete { webhook, yes } => {
            let id = by_name(api, PATH, "webhook", &webhook).await?;
            confirm(g, yes, &format!("Delete webhook {webhook}? Its URL stops working."))?;
            api.call(Method::DELETE, &format!("{PATH}/{}", enc(&id)), None).await?;
            Ok(())
        }
        WebhooksCmd::Rotate { webhook, yes } => {
            let id = by_name(api, PATH, "webhook", &webhook).await?;
            confirm(g, yes, &format!("Rotate webhook {webhook}? The old URL and secret stop working."))?;
            let v = api.post(&format!("{PATH}/{}/rotate", enc(&id)), &json!({})).await?;
            crate::history::capture::sensitive();
            show(g, &v, None)
        }
        WebhooksCmd::Deliveries { webhook } => {
            let id = by_name(api, PATH, "webhook", &webhook).await?;
            show(g, &api.get(&format!("{PATH}/{}/deliveries", enc(&id))).await?, Some(DELIVERY_COLS))
        }
    }
}
