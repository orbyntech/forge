//! Updating and deleting stacks.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_catalog::stacks::{self as cat};
use forge_core::ports::ServerRepository;
use forge_core::stacks::{Stack, StackRepository, StackRevision};
use forge_core::{Action, EntityKind, EntityRef, ServerId, StackId, Timestamp};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{StacksArea, StacksState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::stacks::{Plan, open_env, preview, seal_env};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    /// New compose content (a new revision when it or the `.env` differs).
    #[serde(default)]
    pub content: Option<String>,
    /// New `.env` content; omitted keeps the stored variables.
    #[serde(default)]
    pub env: Option<String>,
    #[serde(default)]
    pub dir: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The stack's `updated_at` when the editor loaded it. A different
    /// value means someone changed the stack since: `409 stale_version`.
    #[serde(default)]
    pub version: Option<i64>,
    /// Variables set (`Some`) or removed (`None`) over the resulting `.env`;
    /// not part of the API (a webhook's `FORGE_TAG`).
    #[serde(skip)]
    #[schemars(skip)]
    pub env_set: BTreeMap<String, Option<String>>,
}

/// The `.env` variable a stack webhook's tag sets (issue #95): the compose
/// file chooses which images follow it (`image: app:${FORGE_TAG}`).
pub const TAG_VARIABLE: &str = "FORGE_TAG";

/// Whether `compose` refers to [`TAG_VARIABLE`] (`${FORGE_TAG}`,
/// `${FORGE_TAG:-latest}` or `$FORGE_TAG`).
#[must_use]
pub fn uses_tag_variable(compose: &str) -> bool {
    compose.contains(&format!("${{{TAG_VARIABLE}}}"))
        || compose.contains(&format!("${{{TAG_VARIABLE}:"))
        || compose.contains(&format!("${{{TAG_VARIABLE}-"))
        || compose.match_indices(&format!("${TAG_VARIABLE}")).any(|(at, m)| {
            compose[at + m.len()..].chars().next().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
        })
}

/// Sets (or with `None` removes) the stack's [`TAG_VARIABLE`] as a new
/// revision, audited as `stack.update`. Refused when the compose file does
/// not use it, since the tag would change nothing. Returns the value it had.
pub(crate) async fn set_tag(
    state: &StacksArea,
    caller: &Caller,
    id: StackId,
    tag: Option<&str>,
) -> ApiResult<Option<String>> {
    let stack = load(state, id).await?;
    let rev =
        state.store.get_revision(id, stack.revision).await?.ok_or_else(|| ApiError::not_found("revision missing"))?;

    if tag.is_some() && !uses_tag_variable(&rev.content) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            crate::error_codes::INVALID,
            format!(
                "the stack's compose file does not use ${{{TAG_VARIABLE}}}; write the images that follow a delivery's tag as `image: <repo>:${{{TAG_VARIABLE}}}`"
            ),
        ));
    }

    let previous =
        open_env(&state.envelope, id, stack.env_sealed.as_deref()).map_err(internal_with_detail)?.remove(TAG_VARIABLE);
    let input = UpdateInput {
        content: None,
        env: None,
        dir: None,
        note: Some(match tag {
            Some(t) => format!("webhook: {TAG_VARIABLE}={t}"),
            None => format!("webhook: {TAG_VARIABLE} restored"),
        }),
        version: None,
        env_set: BTreeMap::from([(TAG_VARIABLE.to_owned(), tag.map(str::to_owned))]),
    };
    update_stack(state, caller, id, input, None).await?;

    Ok(previous)
}

pub(crate) fn stale_version() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        crate::error_codes::STALE_VERSION,
        "the stack changed since you loaded it; reload it and apply your change again",
    )
}

pub async fn update(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Json(input): Json<UpdateInput>,
) -> ApiResult<Json<Value>> {
    let (stack, p) = update_stack(&state, &caller, id, input, None).await?;

    Ok(Json(json!({ "stack": stack, "preview": preview(&p) })))
}

/// Saves a new revision (when the content differs), the `.env` and the
/// folder; `default_server` moves the stack's default node (`forge stacks
/// apply`). Audited as `stack.update`.
pub(crate) async fn update_stack(
    state: &StacksArea,
    caller: &Caller,
    id: StackId,
    input: UpdateInput,
    default_server: Option<ServerId>,
) -> ApiResult<(Stack, Plan)> {
    let mut stack = load(state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;

    if input.version.is_some_and(|v| v != stack.updated_at.0) {
        return Err(stale_version());
    }

    let ns = ns_name(state, stack.environment_id).await?;
    let current =
        state.store.get_revision(id, stack.revision).await?.ok_or_else(|| ApiError::not_found("revision missing"))?;

    let stored_env = open_env(&state.envelope, id, stack.env_sealed.as_deref()).map_err(internal_with_detail)?;
    let mut env = env_input(input.env.as_deref())?.unwrap_or_else(|| stored_env.clone());

    for (k, v) in &input.env_set {
        match v {
            Some(v) => env.insert(k.clone(), v.clone()),
            None => env.remove(k),
        };
    }

    let env_changed = env != stored_env;

    if input.dir.is_some() {
        let deployed = !state.store.list_nodes(id).await?.is_empty();
        let dir = check_dir(input.dir.as_deref())?;
        if deployed && dir != stack.dir {
            return Err(ApiError::conflict("take the stack down before moving its folder"));
        }

        stack.dir = dir;
    }

    if let Some(server) = default_server
        && server != stack.default_server
    {
        let s = state.store.get_server(server).await.map_err(|_| ApiError::not_found("node not found"))?;
        if s.workspace_id != stack.workspace_id {
            return Err(ApiError::bad_request("the node is in another organization"));
        }

        caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, server)).await?;
        stack.default_server = server;
    }

    let content = input.content.unwrap_or_else(|| current.content.clone());
    let p = match swarm_plan(state, caller, stack.environment_id, &stack.name, &content, &env).await? {
        Some(p) => p,
        None => {
            plan_for(
                state,
                stack.workspace_id,
                stack.default_server,
                &ns,
                &stack.name,
                stack.dir.as_deref(),
                &content,
                &env,
            )
            .await?
        }
    };

    if let Some(f) = p.report.findings.iter().find(|f| f.severity == cat::Severity::Blocked) {
        return Err(ApiError::bad_request(
            cat::Report { findings: vec![f.clone()], privileged: false }.ensure(true).err().unwrap_or_default(),
        ));
    }

    // Claim the edit atomically: of two saves that read the same stack,
    // only one gets past this; the other answers 409. The new timestamp is
    // always later than the one read, so the version changes.
    let now = Timestamp(state.clock.now().0.max(stack.updated_at.0 + 1));
    if !state.store.claim_stack_edit(id, stack.updated_at, now).await? {
        return Err(stale_version());
    }

    let mut new_rev = None;

    // A changed `.env` is a new revision too, even with the same compose
    // text: rollouts skip nodes already at the current revision, so an
    // env-only change would otherwise never reach them.
    if content != current.content || env_changed {
        let rev = StackRevision {
            stack_id: id,
            revision: 0,
            sha256: sha256(&content),
            content,
            note: input.note.clone(),
            author: caller.principal(),
            created_at: now,
        };
        let n = state.store.add_revision(&rev).await?;
        new_rev = Some((n, rev.sha256));
        stack.revision = n;
    }

    stack.env_sealed = seal_env(&state.envelope, id, &env).map_err(internal_with_detail)?;
    stack.env_keys = env.keys().cloned().collect();
    stack.updated_at = now;
    state.store.put_stack(&stack).await?;
    caller
        .audit(
            forge_core::audit_actions::STACK_UPDATE,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({
                "stack": stack.name, "revision": new_rev.as_ref().map(|r| r.0), "sha256": new_rev.as_ref().map(|r| &r.1),
                "env_keys": stack.env_keys, "env_changed": env_changed, "privileged": p.report.privileged,
            }),
        )
        .await;

    Ok((stack, p))
}

pub async fn delete(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<StatusCode> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;

    if !state.store.list_nodes(id).await?.is_empty() {
        return Err(ApiError::conflict("take the stack down on its nodes first"));
    }

    if stack.deployed_revision > 0 && state.swarm.swarm_of_environment(stack.environment_id).await?.is_some() {
        return Err(ApiError::conflict("remove the stack from the swarm first"));
    }

    state.store.delete_stack(id).await?;
    caller
        .audit(
            forge_core::audit_actions::STACK_DELETE,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({ "stack": stack.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
