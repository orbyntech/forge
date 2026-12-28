//! After placing a service: what its nodes lack (D-331).

use forge_api_types::service::NodeCheckInput;

use crate::api::Api;
use crate::support::lookup::enc;

/// Warns on stderr about each Docker network or address the service names
/// and a node does not have. The service is placed already, so a question
/// that fails (an older server, a role without the right) is passed over:
/// the deploy checks again and refuses.
pub(crate) async fn warn_about_gaps(api: &mut Api, service: &str, nodes: &[String]) {
    let Ok(server_ids) = nodes.iter().map(|n| n.parse()).collect::<Result<Vec<_>, _>>() else { return };
    let Ok(body) = serde_json::to_value(NodeCheckInput { server_ids }) else { return };
    let Ok(gaps) = api.post(&format!("/api/v1/services/{}/node-check", enc(service)), &body).await else { return };

    for gap in gaps.as_array().into_iter().flatten() {
        if let Some(message) = gap["message"].as_str() {
            crate::errln!("warning: {message}. A deploy is refused until then.");
        }
    }
}
