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

/// D-336: a connector never runs a command on a node or in a container,
/// opens a terminal, or touches the rules and approvals for them.
#[test]
fn no_tool_reaches_commands_or_their_rules() {
    for t in TOOLS {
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
