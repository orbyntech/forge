//! Deploying from CI (`guides/deploy-from-ci.md`): a service account whose
//! only access is a profile on one service plans and applies a deployment,
//! and reads the workspace record the CLI uses to check that the token
//! reached the deployment it expects.

use reqwest::StatusCode;
use serde_json::json;

use crate::common::*;

const DOC: &str = "apiVersion: forge/v1\nkind: Deployment\nmetadata:\n  name: web\n  environment: web-prod\nspec:\n  runtime: container\n  artifact:\n    image: nginx:1.27\n  strategy:\n    type: recreate\n";

#[tokio::test]
async fn a_token_scoped_to_one_service_plans_applies_and_reads_the_workspace() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;

    // The service, placed on a node.
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let svc_id = crate::app_deploy::container(&admin, "web", server).await;

    // The guide's service account: `view`, `deploy`, `job.create` on the service only.
    let (_, sa) = admin.post("/api/v1/service-accounts", json!({"name": "ci-web"})).await;
    let sa_id = sa["id"].as_str().unwrap().to_owned();
    let actions = json!({"name": "CI deployer", "actions": ["view", "deploy", "job.create"]});
    let (_, profile) = admin.post("/api/v1/access/profiles", actions).await;
    let scope = format!("service:{svc_id}");
    let assign = json!({"user_id": sa_id, "profile_id": profile["id"], "scope": scope});
    let (s, a) = admin.post("/api/v1/access/assignments", assign).await;
    assert_eq!(s, StatusCode::CREATED, "{a}");
    let (_, t) = admin.post(&format!("/api/v1/service-accounts/{sa_id}/tokens"), json!({"name": "gha"})).await;
    let mut ci = Client::anonymous(&h.base);
    ci.bearer = t["secret"].as_str().map(str::to_owned);

    // The CLI's deployment check reads the workspace record.
    let (s, ws) = ci.get("/api/v1/workspace").await;
    assert_eq!(s, StatusCode::OK, "{ws}");
    assert_eq!(ws["id"], json!(h.default_org));

    // `forge deploy plan` and `forge deploy apply`.
    let (s, plan) = ci.post("/api/v1/deployments/plan", json!({"yaml": DOC})).await;
    assert_eq!(s, StatusCode::OK, "{plan}");
    let (s, started) = ci.post("/api/v1/deployments", json!({"yaml": DOC})).await;
    assert!(s.is_success(), "{s} {started}");

    // Still nothing beyond the service: no workspace-wide reads or writes.
    assert_eq!(ci.get("/api/v1/tenants").await.0, StatusCode::FORBIDDEN);
    assert_eq!(ci.post("/api/v1/clusters", json!({"name": "x"})).await.0, StatusCode::FORBIDDEN);

    // A service account with no assignment may not read the record.
    let (_, bare) = admin.post("/api/v1/service-accounts", json!({"name": "bare"})).await;
    let path = format!("/api/v1/service-accounts/{}/tokens", bare["id"].as_str().unwrap());
    let (_, t) = admin.post(&path, json!({"name": "t"})).await;
    let mut other = Client::anonymous(&h.base);
    other.bearer = t["secret"].as_str().map(str::to_owned);
    assert_eq!(other.get("/api/v1/workspace").await.0, StatusCode::FORBIDDEN);

    // The same profile through a group counts too.
    let (_, g) = admin.post("/api/v1/access/groups", json!({"name": "ci"})).await;
    let g_id = g["id"].as_str().unwrap();
    let member = format!("/api/v1/access/groups/{g_id}/members/{}", bare["id"].as_str().unwrap());
    let (s, m) = admin.put(&member, json!({})).await;
    assert!(s.is_success(), "{s} {m}");
    let assign = json!({"group_id": g_id, "profile_id": profile["id"], "scope": format!("service:{svc_id}")});
    let (s, a) = admin.post("/api/v1/access/assignments", assign).await;
    assert_eq!(s, StatusCode::CREATED, "{a}");
    assert_eq!(other.get("/api/v1/workspace").await.0, StatusCode::OK);
}
