//! Deploy webhooks: the body of creating or changing one.

use forge_core::UserId;
use forge_core::webhooks::{Signature, WebhookTarget};
use serde::{Deserialize, Serialize};

/// `POST /webhooks` and `PUT /webhooks/{id}`: the whole webhook. A field
/// left out takes its default, so an update that leaves out `tag_pattern` or
/// `run_as` clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WebhookBody {
    pub name: String,
    /// `{"kind": "service", "id"}` or `{"kind": "stack", "id"}`.
    #[cfg_attr(feature = "schema", schemars(with = "TargetSchema"))]
    pub target: WebhookTarget,
    /// `none`, `github`, `gitlab` or `forge`.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub signature: Signature,
    /// Tags a delivery may deploy, e.g. `v*`; absent: the tag stays.
    #[serde(default)]
    pub tag_pattern: Option<String>,
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// The service account (user id) a delivery runs as; absent: the person
    /// who created or last changed the webhook.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub run_as: Option<UserId>,
    /// Create a service account for this webhook, allowed to deploy only its
    /// target, and run deliveries as it. Not together with `run_as`.
    #[serde(default)]
    pub create_service_account: bool,
}

const fn enabled() -> bool {
    true
}

/// The JSON form of a [`WebhookTarget`], for the OpenAPI document only.
#[cfg(feature = "schema")]
#[derive(Debug, schemars::JsonSchema)]
pub struct TargetSchema {
    /// `service` or `stack`.
    pub kind: String,
    pub id: String,
}

#[cfg(test)]
mod tests;
