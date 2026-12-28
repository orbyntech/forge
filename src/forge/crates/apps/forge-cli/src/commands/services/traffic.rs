//! `forge services traffic`: whether unhealthy copies leave the service's
//! endpoints (D-330).

use clap::{Args, ValueEnum};
use forge_api_types::service::TrafficInput;
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Format};
use crate::support::lookup::{add_node_names, enc};
use crate::support::resolve::resolve_app;

use super::service_id;

/// What happens to a copy whose node reports it unhealthy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Unhealthy {
    /// It gets no requests while another copy is healthy.
    TakeOut,
    /// It keeps getting requests.
    Keep,
}

#[derive(Args, Debug)]
pub struct TrafficArgs {
    #[arg(id = "service", value_name = "SERVICE")]
    pub app: String,
    /// `take-out` or `keep`; leave it out to show the setting.
    #[arg(long, value_enum)]
    pub unhealthy: Option<Unhealthy>,
    #[arg(long)]
    pub environment: Option<String>,
}

/// One sentence for people. `rows` are the copies that are out.
fn describe(on: bool, rows: &[Value]) -> String {
    let nodes: Vec<&str> = rows.iter().filter_map(|r| r["node"].as_str()).collect();

    match (on, nodes.as_slice()) {
        (false, []) => "Unhealthy copies keep getting requests".to_owned(),
        (true, []) => "Unhealthy copies get no requests while another copy is healthy; none is out now".to_owned(),
        (true, n) => format!("Unhealthy copies get no requests. Out now: {}", n.join(", ")),
        (false, n) => format!("Unhealthy copies keep getting requests. Coming back: {}", n.join(", ")),
    }
}

pub(crate) async fn traffic(g: &Global, api: &mut Api, a: &TrafficArgs) -> Result<()> {
    let app = resolve_app(api, &a.app, a.environment.as_deref()).await?;
    let path = format!("/api/v1/services/{}", enc(&service_id(&app)));

    let view = match a.unhealthy {
        None => api.get(&path).await?["traffic"].clone(),
        Some(u) => {
            let body = serde_json::to_value(TrafficInput { take_out_unhealthy: u == Unhealthy::TakeOut })?;
            api.call(reqwest::Method::PUT, &format!("{path}/traffic"), Some(&body)).await?
        }
    };

    if g.output != Format::Table {
        out::result(g.output, &view, None);
        return Ok(());
    }

    let mut rows: Vec<Value> = view["taken_out"].as_array().into_iter().flatten().cloned().collect();
    add_node_names(api, &mut rows, "server_id").await;
    crate::outln!("{}", describe(view["take_out_unhealthy"] == true, &rows));

    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_setting_reads_as_a_sentence() {
        let out = [json!({ "node": "lab-b" })];

        assert_eq!(describe(false, &[]), "Unhealthy copies keep getting requests");
        assert!(describe(true, &[]).ends_with("none is out now"));
        assert!(describe(true, &out).ends_with("Out now: lab-b"));
        assert!(describe(false, &out).ends_with("Coming back: lab-b"));
    }
}
