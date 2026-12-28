//! `forge webhooks`: deploy webhooks and their deliveries.

use clap::{ArgGroup, Args, Subcommand, ValueEnum};
use forge_api_types::webhook::WebhookBody;
use forge_core::webhooks::WebhookTarget;
use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::Col;
use crate::support::lookup::enc;
use crate::support::resolve::response_id;
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{connect, target};

use crate::support::container::{by_name, name_of, show};

#[derive(ValueEnum, Serialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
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

/// Exactly one of `--service` and `--stack` names what a webhook deploys.
#[derive(Args, Debug)]
#[command(group(ArgGroup::new("target").args(["service", "stack"]).required(true).multiple(false)))]
pub struct WebhookFlags {
    /// Redeploy this service (id or name); or give --stack.
    #[arg(long)]
    pub service: Option<String>,
    /// Redeploy this compose stack (id); or give --service.
    #[arg(long)]
    pub stack: Option<String>,
    #[arg(long, value_enum, default_value = "none")]
    pub signature: Signature,
    /// Tags a delivery may deploy (`v*`); needs a signature.
    #[arg(long)]
    pub tag_pattern: Option<String>,
    /// Create or keep it disabled.
    #[arg(long)]
    pub disabled: bool,
    /// Run deliveries as this service account (id, `svc-<name>` or
    /// `<name>`), or `new` for one made for this webhook that may deploy
    /// only its target. Default: you. Needs `access.manage`.
    #[arg(long, value_name = "SERVICE_ACCOUNT|new")]
    pub run_as: Option<String>,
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
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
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
    ("RUN AS", "/run_as_name"),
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

/// The signature kind as the API names it.
const fn signature(s: Signature) -> forge_core::webhooks::Signature {
    match s {
        Signature::None => forge_core::webhooks::Signature::None,
        Signature::Github => forge_core::webhooks::Signature::Github,
        Signature::Gitlab => forge_core::webhooks::Signature::Gitlab,
        Signature::Forge => forge_core::webhooks::Signature::Forge,
    }
}

/// `--run-as` as the body's `run_as` and `create_service_account`.
async fn run_as(api: &mut Api, flag: Option<&str>) -> Result<(Option<forge_core::UserId>, bool)> {
    match flag {
        None => Ok((None, false)),
        Some("new") => Ok((None, true)),
        Some(a) => {
            let id = crate::commands::service_accounts::account_id(api, a).await?;
            Ok((Some(response_id(&id)?), false))
        }
    }
}

async fn webhook_body(api: &mut Api, name: String, f: WebhookFlags) -> Result<Value> {
    let target = match (f.service, f.stack) {
        (Some(s), _) => {
            let app = crate::support::resolve::resolve_app(api, &s, None).await?;
            let id = app["id"].as_str().ok_or_else(|| {
                crate::error::CliError::new(crate::error::Exit::General, "the server returned a service without an id")
            })?;

            WebhookTarget::Service { id: response_id(id)? }
        }
        (None, Some(s)) => WebhookTarget::Stack {
            id: s.parse().map_err(|_| crate::error::CliError::usage(format!("--stack takes a stack id, not `{s}`")))?,
        },
        (None, None) => return Err(crate::error::CliError::usage("give --service or --stack")),
    };

    let (run_as, create_service_account) = run_as(api, f.run_as.as_deref()).await?;
    let body = WebhookBody {
        name,
        target,
        signature: signature(f.signature),
        tag_pattern: f.tag_pattern,
        enabled: !f.disabled,
        run_as,
        create_service_account,
    };

    Ok(serde_json::to_value(body)?)
}

/// Adds each webhook's `run_as_name`: its service account's name, or
/// `creator` when it runs as whoever created or last changed it.
async fn add_run_as_names(api: &mut Api, rows: &mut Value) {
    // Names are a convenience: without them the column shows the account id.
    let accounts = api.get("/api/v1/service-accounts").await.unwrap_or(Value::Null);

    for r in rows.as_array_mut().into_iter().flatten() {
        let name = match r["run_as"].as_str() {
            None => "creator".to_owned(),
            Some(id) => accounts
                .as_array()
                .into_iter()
                .flatten()
                .find(|a| a["id"] == id)
                .and_then(|a| a["name"].as_str())
                .unwrap_or(id)
                .to_owned(),
        };

        r["run_as_name"] = Value::String(name);
    }
}

pub async fn webhooks(g: &Global, cmd: WebhooksCmd) -> Result<()> {
    const PATH: &str = "/api/v1/webhooks";
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let api = &mut api;

    match cmd {
        WebhooksCmd::List => {
            let mut rows = api.get(PATH).await?;
            add_run_as_names(api, &mut rows).await;
            show(g, &rows, Some(WEBHOOK_COLS))
        }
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
            let webhook = name_of(api, PATH, &id, &webhook).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Delete webhook {webhook}? Its URL stops working."),
                    expected: &webhook,
                    yes,
                },
            )?;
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

#[cfg(test)]
mod tests;
