//! `forge deploy strategy`: whether **Deploy**, webhooks and watched tags
//! roll a service out with its release strategy (D-313).

use clap::ValueEnum;
use forge_api_types::deployment::StrategyInput;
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

/// One sentence for people.
fn describe(v: &Value) -> String {
    let strategy = v["strategy"].as_str().unwrap_or("rolling");

    match (v["mode"].as_str(), v["active"] == true) {
        (_, true) => format!("On: deploys roll out with the {strategy} strategy"),
        (Some("auto"), false) => "Off until an endpoint routes to the service: deploys replace it in place".to_owned(),
        _ => "Off: deploys replace the service in place".to_owned(),
    }
}

/// Shows the setting, after changing it to `set` when given.
pub(super) async fn run(
    g: &Global,
    api: &mut Api,
    svc: &super::ServiceArg,
    set: Option<Follow>,
    allow_name_change: bool,
) -> Result<()> {
    let id = service_id(api, svc).await?;

    let view = match set {
        Some(f) => {
            let body = serde_json::to_value(StrategyInput { follow: f == Follow::On, allow_name_change })?;
            api.call(reqwest::Method::PUT, &format!("/api/v1/services/{}/deploy-strategy", enc(&id)), Some(&body))
                .await?
        }
        None => api.get(&format!("/api/v1/services/{}", enc(&id))).await?["deploy_strategy"].clone(),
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
