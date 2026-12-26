//! Previewing and creating stacks, from compose, a template or one container.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_catalog::stacks::{self as cat, valid_stack_name};
use forge_core::stacks::{Stack, StackKind, StackRevision};
use forge_core::{Action, EntityKind, EntityRef, EnvironmentId, ServerId, StackId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{StacksArea, StacksState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};
use forge_stacks::stacks::{ContainerForm, Plan, preview, seal_env};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewInput {
    #[schemars(with = "String")]
    pub environment_id: EnvironmentId,
    /// The node the stack is created from (services without placement run here).
    #[schemars(with = "String")]
    pub server_id: ServerId,
    #[serde(default)]
    pub name: Option<String>,
    pub content: String,
    /// `.env` file content.
    #[serde(default)]
    pub env: Option<String>,
    #[serde(default)]
    pub dir: Option<String>,
}

pub async fn preview_stack(
    State(state): State<StacksState>,
    caller: Caller,
    Json(input): Json<PreviewInput>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::StackManage, ns_ref(input.environment_id)).await?;

    // As for create: the node must be in the environment's organization and
    // the caller must manage it (a preview reveals its placement and roots).
    let environment = state.tenancy.get_environment(input.environment_id).await?;
    let server = state.servers.get_server(input.server_id).await.map_err(|_| ApiError::not_found("node not found"))?;
    if server.workspace_id != environment.workspace_id {
        return Err(ApiError::bad_request("the node is in another organization"));
    }

    caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, server.id)).await?;
    let ns = ns_name(&state, input.environment_id).await?;
    let env = env_input(input.env.as_deref())?.unwrap_or_default();
    let dir = check_dir(input.dir.as_deref())?;
    let name = input.name.unwrap_or_else(|| "stack".into());
    let p = match swarm_plan(&state, &caller, input.environment_id, &name, &input.content, &env).await? {
        Some(p) => p,
        None => {
            plan_for(&state, server.workspace_id, server.id, &ns, &name, dir.as_deref(), &input.content, &env).await?
        }
    };

    let mut v = preview(&p);
    v["can_privileged"] = json!(caller.can(Action::StackPrivileged, ns_ref(input.environment_id)).await);

    Ok(Json(v))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    #[schemars(with = "String")]
    pub environment_id: EnvironmentId,
    #[schemars(with = "String")]
    pub server_id: ServerId,
    pub name: String,
    pub content: String,
    #[serde(default)]
    pub env: Option<String>,
    #[serde(default)]
    pub dir: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

pub(crate) async fn create_stack(
    state: &StacksArea,
    caller: &Caller,
    input: CreateInput,
    kind: StackKind,
    env: BTreeMap<String, String>,
) -> ApiResult<(Stack, Plan)> {
    caller.authorize(Action::StackManage, ns_ref(input.environment_id)).await?;

    if !valid_stack_name(&input.name) {
        return Err(ApiError::bad_request("stack names use a-z, 0-9, `-` and `_` (up to 63)"));
    }

    let ns = state.tenancy.get_environment(input.environment_id).await?;
    let ns_s = ns_name(state, ns.id).await?;
    let server = state.servers.get_server(input.server_id).await.map_err(|_| ApiError::not_found("node not found"))?;
    if server.workspace_id != ns.workspace_id {
        return Err(ApiError::bad_request("the node is in another organization"));
    }

    caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, server.id)).await?;

    if state.stacks.stack_by_name(ns.id, &input.name).await?.is_some() {
        return Err(ApiError::conflict(format!("a stack named `{}` exists in this environment", input.name)));
    }

    let dir = check_dir(input.dir.as_deref())?;

    let p = match swarm_plan(state, caller, ns.id, &input.name, &input.content, &env).await? {
        Some(p) => p,
        None => {
            plan_for(state, ns.workspace_id, server.id, &ns_s, &input.name, dir.as_deref(), &input.content, &env)
                .await?
        }
    };

    if let Some(f) = p.report.findings.iter().find(|f| f.severity == cat::Severity::Blocked) {
        return Err(ApiError::bad_request(
            cat::Report { findings: vec![f.clone()], privileged: false }.ensure(true).err().unwrap_or_default(),
        ));
    }

    let now = state.clock.now();
    let id = StackId::new();
    let stack = Stack {
        id,
        workspace_id: ns.workspace_id,
        environment_id: ns.id,
        name: input.name.clone(),
        kind,
        default_server: server.id,
        dir,
        revision: 1,
        deployed_revision: 0,
        env_sealed: seal_env(&state.envelope, id, &env).map_err(internal_with_detail)?,
        env_keys: env.keys().cloned().collect(),
        created_by: caller.principal(),
        created_at: now,
        updated_at: now,
    };
    let rev = StackRevision {
        stack_id: id,
        revision: 1,
        sha256: sha256(&input.content),
        content: input.content,
        note: input.note,
        author: caller.principal(),
        created_at: now,
    };
    state.stacks.create_stack(&stack, &rev).await?;
    caller
        .audit(
            forge_core::audit_actions::STACK_CREATE,
            &ns_ref(ns.id),
            Some(ns.workspace_id),
            json!({
                "stack": stack.name, "kind": kind.as_str(), "revision": 1, "sha256": rev.sha256,
                "services": p.services(), "nodes": p.nodes.iter().map(|n| &n.hostname).collect::<Vec<_>>(),
                "privileged": p.report.privileged, "env_keys": stack.env_keys,
            }),
        )
        .await;

    Ok((stack, p))
}

pub async fn create(
    State(state): State<StacksState>,
    caller: Caller,
    Json(input): Json<CreateInput>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let env = env_input(input.env.as_deref())?.unwrap_or_default();
    let (stack, p) = create_stack(&state, &caller, input, StackKind::Compose, env).await?;

    Ok((StatusCode::CREATED, Json(json!({ "stack": stack, "preview": preview(&p) }))))
}

/// `GET /stack-templates`: the compose app templates (D-160).
pub async fn templates(
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<&'static [forge_catalog::stack_templates::Template]>> {
    caller.authorize(Action::View, EntityRef::new(EntityKind::Workspace, ws)).await?;
    Ok(Json(forge_catalog::stack_templates::TEMPLATES))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FromTemplateInput {
    /// A template id from `GET /stack-templates`.
    pub template: String,
    #[schemars(with = "String")]
    pub environment_id: EnvironmentId,
    #[schemars(with = "String")]
    pub server_id: ServerId,
    pub name: String,
    /// Variable values; empty secrets are generated.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    /// The template's compose file with other image versions, instead of its
    /// own. Checked like the content of any stack.
    #[serde(default)]
    pub content: Option<String>,
}

/// `POST /stacks/from-template`: a compose stack from a template, through
/// the same checks as any stack (policy, sealed `.env`, audit).
pub async fn from_template(
    State(state): State<StacksState>,
    caller: Caller,
    Json(input): Json<FromTemplateInput>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let t = forge_catalog::stack_templates::find(&input.template)
        .ok_or_else(|| ApiError::bad_request(format!("unknown template `{}`", input.template)))?;
    let env = forge_catalog::stack_templates::render_env(t, &input.values, forge_secrets::crypto::random_token::<24>)
        .map_err(ApiError::bad_request)?;

    let note = match &input.content {
        Some(c) if c != t.compose => format!("from the {} template, edited", t.title),
        _ => format!("from the {} template", t.title),
    };

    let stack_input = CreateInput {
        environment_id: input.environment_id,
        server_id: input.server_id,
        name: input.name,
        content: input.content.unwrap_or_else(|| t.compose.to_owned()),
        env: Some(env),
        dir: None,
        note: Some(note),
    };

    create(State(state), caller, Json(stack_input)).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContainerInput {
    #[schemars(with = "String")]
    pub environment_id: EnvironmentId,
    #[schemars(with = "String")]
    pub server_id: ServerId,
    #[serde(default)]
    pub dir: Option<String>,
    #[schemars(with = "serde_json::Value")]
    pub container: ContainerForm,
    /// Start it right away (default).
    #[serde(default = "yes")]
    pub start: bool,
}

pub(crate) const fn yes() -> bool {
    true
}

/// **Create container**: a one-service stack named after the container.
pub async fn create_container(
    State(state): State<StacksState>,
    caller: Caller,
    Json(input): Json<ContainerInput>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let (content, env) = input.container.to_compose().map_err(ApiError::bad_request)?;
    let name = input.container.name.to_ascii_lowercase().replace('.', "-");
    let create = CreateInput {
        environment_id: input.environment_id,
        server_id: input.server_id,
        name,
        content,
        env: None,
        dir: input.dir,
        note: Some("Create container".into()),
    };
    let (stack, p) = create_stack(&state, &caller, create, StackKind::Container, env).await?;

    let jobs = if input.start {
        let jobs = deploy_jobs(&state, &caller, &stack, &p, stack.revision, &[], true).await?;
        note_deploy(&state, &caller, &stack, forge_core::deploy_feed::DeploySource::Stack, &jobs).await;
        jobs
    } else {
        Vec::new()
    };

    Ok((StatusCode::CREATED, Json(json!({ "stack": stack, "preview": preview(&p), "jobs": jobs }))))
}
