use base64::Engine as _;
use forge_core::model::{AgentConnection, AgentMode};
use serde_json::json;

use crate::auth::McpDispatch;

use super::*;

#[test]
fn every_tool_wraps_a_real_route_with_its_method() {
    for t in TOOLS {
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

    let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), TOOLS.len(), "tool names are unique");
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
    for t in TOOLS {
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
}

#[test]
fn modern_results_are_complete_and_never_shared() {
    let r = complete(cacheable(json!({ "tools": [] })));
    assert_eq!(r["resultType"], "complete");
    assert_eq!((r["ttlMs"].as_i64(), r["cacheScope"].as_str()), (Some(0), Some("private")));
    assert_eq!(r["_meta"][protocol::META_SERVER_INFO]["name"], "orbyn-forge");
    assert_eq!(r["_meta"][protocol::META_SERVER_INFO]["version"], env!("CARGO_PKG_VERSION"));
}
