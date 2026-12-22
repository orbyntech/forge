//! Per-tool field allowlists: what of a REST result an agent may see
//! (D-292, D-293). Tools not named here return the handler's own view,
//! which redaction then passes (D-290).

use serde_json::Value;

/// Fields a site result keeps: not its configuration, which can hold
/// basic-auth hashes and headers with tokens.
const SITE_FIELDS: &[&str] = &["id", "workspace_id", "name", "edge_status", "created_at", "updated_at"];
/// Fields an alert rule keeps: not its `spec` (thresholds, notification settings).
const RULE_FIELDS: &[&str] =
    &["id", "workspace_id", "name", "description", "enabled", "severity", "scope", "subject", "revision", "updated_at"];
/// Fields a release keeps: not its spec, environment, artifact or source
/// document, which can hold credentials.
const RELEASE_FIELDS: &[&str] =
    &["id", "service_id", "workspace_id", "number", "description", "created_by", "created_at"];
/// Fields a deployment keeps: not its plan or pending request.
const DEPLOYMENT_FIELDS: &[&str] = &[
    "id",
    "service_id",
    "workspace_id",
    "release_id",
    "release_number",
    "from_release",
    "kind",
    "strategy",
    "state",
    "job_id",
    "step",
    "error",
    "created_by",
    "created_at",
    "updated_at",
    "finished_at",
];

/// Keeps only `fields` of an object, or of each object in an array.
fn keep(v: &mut Value, fields: &[&str]) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(|i| keep(i, fields)),
        Value::Object(m) => m.retain(|k, _| fields.contains(&k.as_str())),
        _ => {}
    }
}

/// Keeps `outer` of `v`, and [`DEPLOYMENT_FIELDS`] of its `deployment`.
fn keep_deployment(v: &mut Value, outer: &[&str]) {
    keep(v, outer);

    if let Some(d) = v.get_mut("deployment") {
        keep(d, DEPLOYMENT_FIELDS);
    }
}

/// Applies the tool's allowlist to a REST result before the model sees it.
pub(crate) fn project(tool: &str, v: &mut Value) {
    match tool {
        "forge_list_sites" | "forge_get_site" => keep(v, SITE_FIELDS),
        "forge_list_alert_rules" => keep(v, RULE_FIELDS),
        "forge_list_releases" | "forge_get_release" => keep(v, RELEASE_FIELDS),
        // `DeploymentView` flattens the deployment into the top level.
        "forge_get_deployment" => keep(v, &[DEPLOYMENT_FIELDS, &["service", "steps", "events"]].concat()),

        // A started rollout: the deployment record, not its plan (which
        // carries the release's runtime spec) or runtime installs.
        "forge_deploy_release" | "forge_rollback_release" => keep_deployment(v, &["deployment"]),
        _ => {}
    }
}
