//! Which tools an agent mode may call and how they are described.

use forge_agents::TargetKind;
use forge_agents::operation_key;
use forge_core::model::AgentMode;
use serde_json::{Map, Value, json};

use super::*;

/// Tools an approval can hold: the catalog and the lifecycle tools.
/// Preview tools are reads and never wait for a person.
pub(crate) fn tool(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().chain(LIFECYCLE_TOOLS).find(|t| t.name == name)
}

/// Whether approving the tool needs an MFA-verified session: the route's
/// Cedar action is under the MFA guardrail, or the tool is destructive (its
/// handler may resolve a guarded action from the request, such as
/// `stack.privileged` for a deploy, which the route alone does not show).
pub(crate) fn needs_mfa(t: &Tool) -> bool {
    t.effect == Effect::Destructive || route_needs_mfa(t)
}

pub(crate) fn route_needs_mfa(t: &Tool) -> bool {
    let full = format!("/api/v1{}", t.route);
    super::openapi::ROUTES
        .iter()
        .find(|r| r.method == t.method && r.path == full)
        .and_then(|r| r.action)
        .and_then(|a| forge_core::Action::ALL.iter().find(|x| format!("{x:?}") == a))
        .is_some_and(|a| super::openapi::mfa_actions().contains(a.as_str()))
}

/// What a call does in a mode (D-073).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Run,
    /// Waits for the person's approval in the console.
    Approve,
    Refuse,
}

/// Reads run; changes are refused in read-only, wait for approval in Ask,
/// and run in Auto, except destructive and MFA-guarded tools, which always
/// wait for a person.
pub(crate) fn decision(t: &Tool, mode: AgentMode) -> Decision {
    let sensitive = needs_mfa(t) || t.effect == Effect::Destructive;

    match (t.effect, mode) {
        (Effect::Read, _) if !sensitive => Decision::Run,
        (_, AgentMode::ReadOnly) => Decision::Refuse,
        (_, AgentMode::Ask) => Decision::Approve,
        (_, AgentMode::Auto) if sensitive => Decision::Approve,
        (_, AgentMode::Auto) => Decision::Run,
    }
}

/// Tools that return file contents. On the whole-node root they can expose
/// any readable file on the node (configuration with secrets, keys), so a
/// call there waits for the person in every mode (#13 inventory). On a named
/// file root they run like other reads.
pub(crate) const CONTENT_READS: [&str; 2] = ["forge_read_file", "forge_search_files"];

/// [`decision`] for one call, which also looks at its arguments.
pub(crate) fn call_decision(t: &Tool, mode: AgentMode, args: &Value) -> Decision {
    let whole_node = args.get("root").and_then(Value::as_str) == Some(NODE_ROOT);

    match decision(t, mode) {
        Decision::Run if whole_node && CONTENT_READS.contains(&t.name) => Decision::Approve,
        d => d,
    }
}

/// Tools listed for the connection.
pub(crate) fn usable(t: &Tool, mode: AgentMode) -> bool {
    decision(t, mode) != Decision::Refuse
}

/// Whether a connection in `mode` may still have the tool `name` run, for
/// an approval queued earlier (the mode or the server cap may have changed).
pub(crate) fn still_allowed(name: &str, mode: AgentMode) -> bool {
    tool(name).is_some_and(|t| usable(t, mode))
}

/// Which record names a tool's target environment, and the argument that
/// holds its id (D-364).
pub(crate) fn target_ref<'a>(name: &str, args: &'a Value) -> (TargetKind, Option<&'a str>) {
    let (kind, arg) = match name {
        "forge_get_stack"
        | "forge_stack_revisions"
        | "forge_refresh_stack"
        | "forge_stack_service_action"
        | "forge_deploy_stack" => (TargetKind::Stack, "stack"),
        "forge_get_service"
        | "forge_list_releases"
        | "forge_get_release"
        | "forge_service_instance_action"
        | "forge_deploy_release"
        | "forge_rollback_release" => (TargetKind::Service, "service"),
        _ => return (TargetKind::None, None),
    };

    (kind, args.get(arg).and_then(Value::as_str))
}

/// List tools a scoped connection keeps, so it can find its own resources.
/// Their results are cut to the scope after Cedar has filtered them.
pub(crate) const SCOPED_LISTS: [&str; 4] =
    ["forge_list_projects", "forge_list_environments", "forge_list_stacks", "forge_list_services"];

/// Tools a scoped connection is offered (D-365): those whose target Forge
/// resolves to one environment, the lists in [`SCOPED_LISTS`] and the status
/// of its own approvals. Fleet-wide reads (nodes, jobs, files, the audit
/// log) cannot be limited to a project, so a scoped connection does not get
/// them.
pub(crate) fn scoped_tool(name: &str) -> bool {
    name == "forge_approval_status"
        || SCOPED_LISTS.contains(&name)
        || target_ref(name, &Value::Null).0 != TargetKind::None
}

pub(crate) fn input_schema(t: &Tool) -> Value {
    let mut props = Map::new();
    let mut required = Vec::new();

    for a in t.args {
        let mut schema = match a.ty {
            "array" => json!({ "type": "array", "items": { "type": "string" }, "description": a.description }),
            ty => json!({ "type": ty, "description": a.description }),
        };

        if let Some(values) = allowed_values(t.name, a.name) {
            schema["enum"] = Value::from(values.to_vec());
        }

        props.insert(a.name.into(), schema);

        if a.required {
            required.push(a.name);
        }
    }

    // Every change takes the agent's own key for it (D-366).
    if t.effect != Effect::Read {
        props.insert(
            operation_key::ARGUMENT.into(),
            json!({
                "type": "string",
                "description": operation_key::DESCRIPTION,
                "pattern": operation_key::PATTERN,
                "maxLength": operation_key::MAX_LEN,
            }),
        );
    }

    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

pub(crate) fn tool_view(t: &Tool, approval: bool) -> Value {
    let description = if approval {
        format!("{} Waits for approval in the Forge console by the person who connected you.", t.description)
    } else {
        t.description.to_owned()
    };

    json!({
        "name": t.name,
        "title": t.title,
        "description": description,
        "inputSchema": input_schema(t),
        "annotations": {
            "title": t.title,
            "readOnlyHint": t.effect == Effect::Read,
            "destructiveHint": t.effect == Effect::Destructive,
            "idempotentHint": t.idempotent,
            "openWorldHint": false,
        },
    })
}
