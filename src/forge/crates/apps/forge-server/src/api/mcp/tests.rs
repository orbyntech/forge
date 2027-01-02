use base64::Engine as _;
use forge_core::model::{AgentConnection, AgentMode};
use serde_json::json;

use crate::auth::McpDispatch;

use super::*;

/// Every tool any Forge may offer.
fn all_tools() -> impl Iterator<Item = &'static Tool> {
    TOOLS.iter().chain(PREVIEW_TOOLS).chain(LIFECYCLE_TOOLS)
}

#[test]
fn every_tool_wraps_a_real_route_with_its_method() {
    for t in all_tools() {
        let full = format!("/api/v1{}", t.route);
        let r = super::super::openapi::ROUTES.iter().find(|r| r.method == t.method && r.path == full);
        assert!(r.is_some(), "{}: no {} {} in the route inventory", t.name, t.method, full);
        assert!(r.is_some_and(|r| r.authenticated), "{}: route must authenticate the caller", t.name);

        if t.method == "GET" {
            assert_eq!(t.effect, Effect::Read, "{}: GET tools are read-only", t.name);
        }

        for a in t.args {
            if let Loc::Path(p) = a.loc {
                assert!(t.route.contains(&format!("{{{p}}}")), "{}: {p} not in {}", t.name, t.route);
            }
        }

        assert!(t.name.starts_with("forge_") && t.name.len() <= 64, "{}", t.name);
    }

    let mut names: Vec<&str> = all_tools().map(|t| t.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all_tools().count(), "tool names are unique");
}

/// D-336: a connector never runs a command on a node or in a container,
/// opens a terminal, or touches the rules and approvals for them.
#[test]
fn no_tool_reaches_commands_or_their_rules() {
    for t in TOOLS.iter().chain(PREVIEW_TOOLS).chain(LIFECYCLE_TOOLS) {
        let closed = ["/exec", "/terminal", "/shell", "/remote-access", "/docker/"];
        assert!(!closed.iter().any(|c| t.route.contains(c)), "{} wraps {}", t.name, t.route);
    }
}

#[test]
fn whole_node_file_contents_wait_for_the_person_in_every_mode() {
    for name in CONTENT_READS {
        let t = tool(name).unwrap_or_else(|| unreachable!());

        for mode in [AgentMode::ReadOnly, AgentMode::Ask, AgentMode::Auto] {
            assert_eq!(call_decision(t, mode, &json!({"root": "node"})), Decision::Approve, "{name}");
            assert_eq!(call_decision(t, mode, &json!({"root": "fr_app"})), Decision::Run, "{name}");
        }
    }

    let list = tool("forge_list_files").unwrap_or_else(|| unreachable!());
    assert_eq!(call_decision(list, AgentMode::ReadOnly, &json!({"root": "node"})), Decision::Run, "listing names only");
}

#[test]
fn modes_limit_what_is_listed() {
    let ro: Vec<&Tool> = TOOLS.iter().filter(|t| usable(t, AgentMode::ReadOnly)).collect();
    assert!(ro.iter().all(|t| t.effect == Effect::Read));

    for t in TOOLS.iter().filter(|t| t.effect == Effect::Write) {
        assert_eq!(decision(t, AgentMode::Auto), Decision::Run, "{}", t.name);
        assert_eq!(decision(t, AgentMode::Ask), Decision::Approve, "{}", t.name);
        assert_eq!(decision(t, AgentMode::ReadOnly), Decision::Refuse, "{}", t.name);
    }

    for t in TOOLS.iter().filter(|t| t.effect == Effect::Destructive) {
        assert_eq!(decision(t, AgentMode::Auto), Decision::Approve, "destructive never runs directly: {}", t.name);
    }
}

#[test]
fn requests_carry_only_the_token_and_the_marker() {
    let c = AgentConnection {
        id: "ac_x".into(),
        user_id: forge_core::UserId::new(),
        client_id: "mcp_x".into(),
        client_name: "x".into(),
        redirect_host: "x".into(),
        resource: "https://f/mcp".into(),
        mode: AgentMode::ReadOnly,
        created_at: forge_core::Timestamp(0),
        last_used_at: None,
        revoked_at: None,
        scope: None,
    };
    let t = tool("forge_list_files").unwrap_or_else(|| unreachable!());
    let req =
        build_request(t, &json!({"node": "abc-1", "root": "fr_app", "path": "/etc/nginx", "hidden": true}), "tok", &c)
            .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(req.uri().path(), "/servers/abc-1/files/list");
    assert!(req.uri().query().unwrap_or_default().contains("path=%2Fetc%2Fnginx"));
    assert_eq!(req.headers().len(), 1, "only Authorization");
    assert_eq!(req.extensions().get::<McpDispatch>().map(|d| d.connection_id.as_str()), Some("ac_x"));

    for bad in [
        json!({"node": "../x", "root": "fr_app"}),
        json!({"node": "a/b", "root": "fr_app"}),
        json!({"node": "x", "root": "fr_app", "extra": 1}),
        json!({"node": "x", "root": "node"}),
        json!({"node": "x"}),
        json!({}),
    ] {
        assert!(build_request(t, &bad, "tok", &c).is_err(), "{bad}");
    }
}

#[test]
fn results_decode_base64_text() {
    let mut v = json!({ "content_b64": base64::engine::general_purpose::STANDARD.encode("hello\n"), "size": 6 });
    decode_text(&mut v);
    assert_eq!(v["content_text"], "hello\n");
    assert!(v.get("content_b64").is_none());
}

/// The tool contract clients depend on: names, routes and effects are
/// stable across protocol revisions.
#[test]
fn the_catalog_is_unchanged() {
    let golden: &[(&str, &str, &str, Effect)] = &[
        ("forge_list_nodes", "GET", "/servers", Effect::Read),
        ("forge_get_node", "GET", "/servers/{id}", Effect::Read),
        ("forge_node_metrics", "GET", "/servers/{id}/metrics", Effect::Read),
        ("forge_list_clusters", "GET", "/clusters", Effect::Read),
        ("forge_list_environments", "GET", "/environments", Effect::Read),
        ("forge_list_jobs", "GET", "/jobs", Effect::Read),
        ("forge_get_job", "GET", "/jobs/{id}", Effect::Read),
        ("forge_job_steps", "GET", "/jobs/{id}/steps", Effect::Read),
        ("forge_list_services", "GET", "/services", Effect::Read),
        ("forge_get_service", "GET", "/services/{id}", Effect::Read),
        ("forge_list_stacks", "GET", "/stacks", Effect::Read),
        ("forge_get_stack", "GET", "/stacks/{id}", Effect::Read),
        ("forge_stack_revisions", "GET", "/stacks/{id}/revisions", Effect::Read),
        ("forge_file_roots", "GET", "/servers/{id}/files/roots", Effect::Read),
        ("forge_list_files", "GET", "/servers/{id}/files/list", Effect::Read),
        ("forge_stat_file", "GET", "/servers/{id}/files/stat", Effect::Read),
        ("forge_read_file", "GET", "/servers/{id}/files/read", Effect::Read),
        ("forge_search_files", "POST", "/servers/{id}/files/search", Effect::Read),
        ("forge_audit_log", "GET", "/audit", Effect::Read),
        ("forge_approval_status", "GET", "/approvals/{id}", Effect::Read),
        ("forge_refresh_stack", "POST", "/stacks/{id}/refresh", Effect::Write),
        ("forge_stack_service_action", "POST", "/stacks/{id}/services", Effect::Write),
        ("forge_cancel_job", "POST", "/jobs/{id}/cancel", Effect::Write),
        ("forge_deploy_stack", "POST", "/stacks/{id}/deploy", Effect::Destructive),
    ];
    let actual: Vec<(&str, &str, &str, Effect)> = TOOLS.iter().map(|t| (t.name, t.method, t.route, t.effect)).collect();
    assert_eq!(actual, golden, "the order is the tools/list order");
}

/// Schemas are plain JSON Schema objects. No property carries
/// `x-mcp-header`: 2026-07-28 clients drop tools whose header mirrors are
/// invalid, and no argument here needs one.
#[test]
fn schemas_are_closed_objects_without_header_mirrors() {
    for t in all_tools() {
        let s = input_schema(t);
        assert_eq!(s["type"], "object", "{}", t.name);
        assert_eq!(s["additionalProperties"], false, "{}", t.name);
        assert!(!s.to_string().contains("x-mcp-header"), "{}", t.name);

        for a in t.args {
            assert!(matches!(a.ty, "string" | "integer" | "boolean" | "array" | "object"), "{}", t.name);
        }
    }
}

#[test]
fn the_connection_table_is_bounded_and_never_evicts_a_live_limit() {
    let limits = McpLimits::with_caps(2, MAX_TOTAL_IN_FLIGHT);
    let a = limits.acquire("ac_a");
    let b = limits.acquire("ac_b");
    assert!(a.is_ok() && b.is_ok());
    assert!(limits.acquire("ac_c").is_err(), "full: a new connection waits");
    drop((a, b));
    assert!(limits.acquire("ac_c").is_err(), "recently used entries are kept, with their limits");
    assert!(limits.acquire("ac_a").is_ok(), "known connections still run");

    // The rate limit survives: a burst is spent and stays spent.
    let limits = McpLimits::default();

    for _ in 0..BURST as u32 {
        assert!(limits.acquire("ac_x").is_ok());
    }

    assert!(limits.acquire("ac_x").is_err());
}

#[test]
fn the_server_wide_bound_holds_across_connections_and_frees_on_drop() {
    // One person reads two metadata documents at once at most.
    let fetches = McpLimits::for_metadata_fetches();
    let held = (fetches.acquire("user:a"), fetches.acquire("user:a"));
    assert!(held.0.is_ok() && held.1.is_ok() && fetches.acquire("user:a").is_err());
    assert!(fetches.acquire("user:b").is_ok(), "another person is not held up");

    let limits = McpLimits::with_caps(10_000, 2);
    let a = limits.acquire("ac_a");
    let b = limits.acquire("ac_b");
    assert!(a.is_ok() && b.is_ok());
    assert!(limits.acquire("ac_c").is_err(), "the whole server is at its bound");
    drop(a);
    assert!(limits.acquire("ac_c").is_ok(), "an ended call frees a slot");
}

#[test]
fn change_tools_take_an_operation_key_and_reads_do_not() {
    for t in TOOLS {
        let s = input_schema(t);
        let key = &s["properties"]["operation_key"];

        assert_eq!(key.is_object(), t.effect != Effect::Read, "{}", t.name);
    }
}

#[test]
fn scoped_connections_get_only_tools_forge_can_place() {
    let scoped: Vec<&str> = TOOLS.iter().map(|t| t.name).filter(|n| scoped_tool(n)).collect();

    assert!(scoped.contains(&"forge_refresh_stack") && scoped.contains(&"forge_approval_status"), "{scoped:?}");
    assert!(!scoped.contains(&"forge_list_nodes") && !scoped.contains(&"forge_read_file"), "{scoped:?}");
    assert!(!scoped.contains(&"forge_cancel_job"), "a job has no environment: {scoped:?}");

    // A scoped agent can find the release number a rollout needs; the other
    // preview tools reach across projects.
    let preview: Vec<&str> = PREVIEW_TOOLS.iter().map(|t| t.name).filter(|n| scoped_tool(n)).collect();
    assert_eq!(preview, ["forge_list_projects", "forge_list_releases", "forge_get_release"]);
}

#[test]
fn modern_results_are_complete_and_never_shared() {
    let r = complete(cacheable(json!({ "tools": [] })));
    assert_eq!(r["resultType"], "complete");
    assert_eq!((r["ttlMs"].as_i64(), r["cacheScope"].as_str()), (Some(0), Some("private")));
    assert_eq!(r["_meta"][protocol::META_SERVER_INFO]["name"], "orbyn-forge");
    assert_eq!(r["_meta"][protocol::META_SERVER_INFO]["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn preview_tools_are_reads_offered_only_when_enabled() {
    let preview = Offer { preview: true, lifecycle: false };

    assert!(PREVIEW_TOOLS.iter().all(|t| t.effect == Effect::Read && t.method == "GET"));
    assert_eq!(catalog(Offer::default()).count(), TOOLS.len());
    assert_eq!(catalog(preview).count(), TOOLS.len() + PREVIEW_TOOLS.len());
    assert!(find_tool("forge_search_logs", Offer::default()).is_none());
    assert!(find_tool("forge_search_logs", preview).is_some());
    assert!(tool("forge_search_logs").is_none(), "never an approval target");
}

#[test]
fn results_keep_only_allowed_fields() {
    let mut sites = json!([{ "id": "s1", "name": "web", "config": { "spec": { "basic_auth": "$2y$hash" } } }]);
    project("forge_list_sites", &mut sites);
    assert_eq!(sites, json!([{ "id": "s1", "name": "web" }]));

    let mut release = json!({
        "id": "r1", "number": 3, "env": [{ "name": "DB_URL", "value": "postgres://u:pw@db/x" }],
        "source": "password: hunter2", "spec": {}, "artifact": {}, "policy": {},
    });
    project("forge_get_release", &mut release);
    assert_eq!(release, json!({ "id": "r1", "number": 3 }));

    let mut rules = json!([{ "id": "a1", "name": "cpu", "spec": { "channels": ["c1"] } }]);
    project("forge_list_alert_rules", &mut rules);
    assert_eq!(rules, json!([{ "id": "a1", "name": "cpu" }]));

    // The shape `DeploymentView` serialises to: the deployment flattened.
    let mut d = json!({
        "id": "d1", "state": "running", "release_number": 4, "job_id": "j1", "error": null,
        "plan": { "x": 1 }, "request": "approve",
        "service": "api", "steps": [], "events": [], "can_control": true, "can_approve": true,
    });
    project("forge_get_deployment", &mut d);
    let want = json!({
        "id": "d1", "state": "running", "release_number": 4, "job_id": "j1", "error": null,
        "service": "api", "steps": [], "events": [],
    });
    assert_eq!(d, want);

    let mut nodes = json!([{ "id": "n1", "anything": 1 }]);
    project("forge_list_nodes", &mut nodes);
    assert_eq!(nodes, json!([{ "id": "n1", "anything": 1 }]), "catalog tools are unchanged");
}

#[test]
fn lifecycle_tools_are_offered_only_when_enabled_and_rollouts_always_wait() {
    let on = Offer { preview: false, lifecycle: true };

    assert!(find_tool("forge_deploy_release", Offer::default()).is_none());
    assert!(find_tool("forge_deploy_release", on).is_some());
    assert_eq!(catalog(on).count(), TOOLS.len() + LIFECYCLE_TOOLS.len());

    for name in ["forge_deploy_release", "forge_rollback_release"] {
        let t = tool(name).unwrap();
        assert!(lifecycle_tool(name));
        assert_eq!(decision(t, AgentMode::Auto), Decision::Approve, "{name}");
        assert_eq!(decision(t, AgentMode::ReadOnly), Decision::Refuse, "{name}");
        assert!(needs_mfa(t), "{name}");
        assert_eq!(target_ref(name, &json!({ "service": "s" })).0, forge_agents::TargetKind::Service);
        assert!(scoped_tool(name), "{name}");
    }
}

#[test]
fn rollouts_bind_an_explicit_release_and_instances_take_only_safe_actions() {
    let deploy = tool("forge_deploy_release").unwrap();
    let svc = "01a1d3c4-8250-754a-988c-8474d92c6a86";
    assert!(plan_request(deploy, &json!({ "service": svc })).is_err(), "release is required");
    assert!(plan_request(deploy, &json!({ "service": svc, "release": "3" })).is_err());
    let (_, uri, body) = plan_request(deploy, &json!({ "service": svc, "release": 3 })).unwrap();
    assert_eq!(uri, format!("/services/{svc}/deployments"));
    assert_eq!(body, Some(json!({ "release": 3 })));

    let act = tool("forge_service_instance_action").unwrap();
    let args = |a: &str| json!({ "service": svc, "node": "01a1d3c4-8250-754a-988c-8474d92c6a87", "action": a });

    for ok in ["start", "stop", "restart"] {
        assert!(plan_request(act, &args(ok)).is_ok(), "{ok}");
    }

    for bad in ["deploy", "prepare", "remove", "logs", "follow", "status", "START", ""] {
        assert!(plan_request(act, &args(bad)).is_err(), "{bad}");
    }

    assert_eq!(input_schema(act)["properties"]["action"]["enum"], json!(["start", "stop", "restart"]));

    // No manifest, spec, environment or path field reaches a lifecycle handler.
    for t in LIFECYCLE_TOOLS {
        for a in t.args {
            assert!(matches!(a.ty, "string" | "integer"), "{}: {}", t.name, a.name);
        }
    }
}

#[test]
fn a_started_rollout_shows_the_deployment_not_its_plan() {
    let v = json!({
        "deployment": { "id": "d1", "state": "running", "job_id": "j1", "plan": { "spec": { "password": "x" } } },
        "plan": { "env": [{ "name": "DB_PASSWORD", "value": "hunter2" }] },
        "installs": [],
    });
    let out = agent_view("forge_deploy_release", v);
    assert_eq!(out["deployment"]["job_id"], "j1");
    assert!(out.get("plan").is_none() && out["deployment"].get("plan").is_none(), "{out}");
    assert!(!out.to_string().contains("hunter2"));
}
