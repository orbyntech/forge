//! `forge deploy strategy`: whether **Deploy**, webhooks and watched tags
//! roll a service out with its release strategy (D-313).

use clap::{Args, ValueEnum};
use forge_api_types::deployment::StrategyInput;
use forge_core::deploy::Strategy;
use serde_json::Value;

use super::service_id;
use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Format};
use crate::support::lookup::enc;

/// What an ordinary deploy of the service does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Follow {
    /// Roll out with the release strategy.
    On,
    /// Replace the copy in place.
    Off,
}

/// How long a rollout waits, in seconds.
#[derive(Debug, Clone, Copy, Args)]
pub struct Timings {
    /// Longest wait for a new copy to become ready.
    #[arg(long, value_name = "SECONDS")]
    pub startup_timeout: Option<u64>,
    /// How long it must then stay ready before it gets traffic.
    #[arg(long, value_name = "SECONDS")]
    pub stabilization: Option<u64>,
    /// How long the old copy keeps running to finish its requests.
    #[arg(long, value_name = "SECONDS")]
    pub drain: Option<u64>,
}

/// The release strategies, as `--type` takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    /// Node by node.
    Rolling,
    /// Every new copy first, then all the traffic at once.
    BlueGreen,
    /// A growing share of the traffic: 10 %, 50 %, then all.
    Canary,
    /// Node by node, each after an approval.
    Manual,
    /// Stop the old copies first: an interruption.
    Recreate,
}

impl From<Kind> for Strategy {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Rolling => Self::Rolling,
            Kind::BlueGreen => Self::BlueGreen,
            Kind::Canary => Self::Canary,
            Kind::Manual => Self::Manual,
            Kind::Recreate => Self::Recreate,
        }
    }
}

/// One sentence for people.
fn describe(v: &Value) -> String {
    let strategy = v["strategy"].as_str().unwrap_or("rolling");

    match (v["mode"].as_str(), v["active"] == true) {
        (_, true) => format!("On: deploys roll out with the {strategy} strategy"),
        (Some("auto"), false) => {
            format!("Off until an endpoint routes to the service, then {strategy}: deploys replace it in place")
        }
        _ => "Off: deploys replace the service in place".to_owned(),
    }
}

/// Shows the setting, after making `change` when it asks for one.
pub(super) async fn run(g: &Global, api: &mut Api, svc: &super::ServiceArg, change: &StrategyInput) -> Result<()> {
    let id = service_id(api, svc).await?;

    let nothing = StrategyInput { allow_name_change: change.allow_name_change, ..StrategyInput::default() };

    let view = match change {
        c if *c == nothing => api.get(&format!("/api/v1/services/{}", enc(&id))).await?["deploy_strategy"].clone(),
        _ => {
            let body = serde_json::to_value(change)?;
            api.call(reqwest::Method::PUT, &format!("/api/v1/services/{}/deploy-strategy", enc(&id)), Some(&body))
                .await?
        }
    };

    if g.output == Format::Table {
        crate::outln!("{}", describe(&view));
    } else {
        out::result(g.output, &view, None);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_setting_reads_as_a_sentence() {
        let on = json!({ "mode": "on", "active": true, "strategy": "blue-green" });
        assert_eq!(describe(&on), "On: deploys roll out with the blue-green strategy");

        let waiting = json!({ "mode": "auto", "active": false, "strategy": "rolling" });
        assert!(describe(&waiting).starts_with("Off until an endpoint"));
        assert!(describe(&json!({ "mode": "off", "active": false })).starts_with("Off: "));
    }
}
