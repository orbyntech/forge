//! The Docker engine answers the collector reads.

use std::collections::HashMap;

use serde::Deserialize;

use super::{Meta, excluded};

#[derive(Debug, Deserialize)]
pub(super) struct Listed {
    #[serde(rename = "Id")]
    pub(super) id: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct Inspect {
    #[serde(rename = "Id")]
    pub(super) id: String,
    #[serde(rename = "Name", default)]
    pub(super) name: String,
    #[serde(rename = "Config")]
    pub(super) config: InspectConfig,
    #[serde(rename = "RestartCount", default)]
    pub(super) restarts: u32,
}

#[derive(Debug, Deserialize)]
pub(super) struct InspectConfig {
    #[serde(rename = "Image", default)]
    pub(super) image: String,
    #[serde(rename = "Labels", default)]
    pub(super) labels: Option<HashMap<String, String>>,
    #[serde(rename = "Tty", default)]
    pub(super) tty: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct Event {
    #[serde(rename = "Action", default)]
    pub(super) action: String,
    #[serde(rename = "Actor")]
    pub(super) actor: Actor,
}

#[derive(Debug, Deserialize)]
pub(super) struct Actor {
    #[serde(rename = "ID", default)]
    pub(super) id: String,
}

fn short(id: &str) -> String {
    id.chars().take(12).collect()
}

impl Inspect {
    pub(super) fn meta(&self) -> Meta {
        let labels = self.config.labels.clone().unwrap_or_default();
        Meta {
            id: short(&self.id),
            name: self.name.trim_start_matches('/').to_owned(),
            image: self.config.image.clone(),
            labels: super::Labels::from_map(&labels),
        }
    }

    pub(super) fn excluded(&self, exclude: &[String]) -> bool {
        let labels = self.config.labels.clone().unwrap_or_default();
        excluded(self.name.trim_start_matches('/'), &labels, exclude)
    }
}
