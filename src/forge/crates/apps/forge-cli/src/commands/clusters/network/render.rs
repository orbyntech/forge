//! The human views of the cluster network: the summary and the node table.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::views::FabricView;
use crate::out::Col;

pub(super) const NODE_COLS: &[Col] = &[
    ("NODE", "/node"),
    ("AGENT", "/agent"),
    ("ADDRESS", "/address"),
    ("MESH_IP", "/mesh_ip"),
    ("STATE", "/state"),
    ("NETWORK", "/network"),
    ("ERROR", "/error"),
];

/// The human summary of `get`.
pub(super) fn summary(cluster: &str, v: &FabricView) -> Value {
    let mut s = Map::new();
    s.insert("cluster".into(), json!(cluster));

    let Some(spec) = &v.spec else {
        s.insert("network".into(), json!("none (save one with `forge clusters network set`)"));

        return Value::Object(s);
    };

    s.insert("subnet".into(), json!(spec.subnet.to_string()));
    s.insert("domain".into(), json!(spec.domain));
    s.insert("port".into(), json!(spec.port));

    if !spec.endpoints.is_empty() {
        let names: HashMap<&str, &str> = v.members.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
        let list: Vec<String> = spec
            .endpoints
            .iter()
            .map(|(id, ep)| format!("{}={ep}", names.get(id.as_str()).copied().unwrap_or(id)))
            .collect();
        s.insert("endpoints".into(), json!(list.join(", ")));
    }

    s.insert("applied".into(), json!(if v.applied() { "yes" } else { "no (run `forge clusters network apply`)" }));
    s.insert("nodes".into(), Value::Array(node_rows(v)));

    Value::Object(s)
}

pub(super) fn node_rows(v: &FabricView) -> Vec<Value> {
    v.members
        .iter()
        .map(|m| {
            let st = v.node_status(&m.id);
            let error = st.error.or(st.network_error).unwrap_or_else(|| "-".into());

            json!({
                "node": m.name,
                "agent": m.status.clone().unwrap_or_else(|| "-".into()),
                "address": m.address.clone().unwrap_or_else(|| "-".into()),
                "mesh_ip": v.node_ip(&m.id).unwrap_or_else(|| "-".into()),
                "state": st.state.unwrap_or_else(|| "not applied".into()),
                "network": st.network.unwrap_or_else(|| "-".into()),
                "error": error,
            })
        })
        .collect()
}
