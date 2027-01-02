//! Jobs: list, inspect, submit, cancel, retry.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::model::{Job, JobFilter, JobStatus, JobStepRecord, NewJob};
use forge_core::ports::JobRepository;
use forge_core::*;
use forge_nodes::container_reads::is_container_read;
use serde::Deserialize;
use serde_json::Value;

use crate::api::areas::AdminState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

fn job_ref(id: JobId) -> EntityRef {
    EntityRef::new(EntityKind::Job, id)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct JobQuery {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    #[serde(default)]
    #[schemars(with = "Option<crate::api::schema_types::JobStatus>")]
    pub status: Option<JobStatus>,
    /// Only jobs of this kind, such as `agent.command`.
    #[serde(default)]
    pub kind: Option<String>,
    /// Only jobs on this resource, such as `service:<id>`.
    #[serde(default)]
    pub resource: Option<String>,
    /// Only jobs submitted by this principal, such as `user:<id>`.
    #[serde(default)]
    pub principal: Option<String>,
    /// Only jobs created at or after this time (epoch ms).
    #[serde(default)]
    pub since: Option<i64>,
    /// Cursor: `<created_at>:<id>` of the last row of the previous page
    /// (tie-safe: jobs of the same millisecond are neither skipped nor
    /// repeated), or a plain time in epoch ms for jobs created before it.
    #[serde(default)]
    pub before: Option<String>,
    /// Rows per page, 1 to 500 (default 100).
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Default and largest page of `GET /jobs`.
const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 500;

/// Rows read at most for one answer while rows are filtered out, in pages
/// of the size asked for.
const MAX_PAGES: usize = 20;

/// Smallest follow-up read (never more than the page asked for).
const MIN_READ: usize = 100;

/// How many rows to read next when `missing` are still to be found: the
/// first read is the whole page, and the later ones only fill its gaps.
fn next_read(limit: usize, missing: usize) -> usize {
    missing.max(MIN_READ).min(limit)
}

/// A `before` cursor: `<ms>` or `<ms>:<job id>`.
fn parse_cursor(s: &str) -> ApiResult<(i64, Option<JobId>)> {
    let bad = || ApiError::bad_request("`before` is `<created_at ms>:<job id>` or a time in epoch ms");
    let (at, id) = s.split_once(':').map_or((s, None), |(a, i)| (a, Some(i)));
    let at = at.trim().parse::<i64>().map_err(|_| bad())?;
    let id = id.map(|i| i.trim().parse::<JobId>().map_err(|_| bad())).transpose()?;

    Ok((at, id))
}

/// `GET /jobs`: newest first, only the jobs the caller may view. The view
/// check runs after the query, so the store is read on until the page is
/// full or the rows run out (at most [`MAX_PAGES`] pages' worth of rows).
pub async fn list(
    State(state): State<AdminState>,
    caller: Caller,
    Query(q): Query<JobQuery>,
) -> ApiResult<Json<Vec<Job>>> {
    let resource = q.resource.as_deref().map(str::parse::<EntityRef>).transpose().map_err(ApiError::bad_request)?;
    let principal = q.principal.as_deref().map(str::parse::<Principal>).transpose().map_err(ApiError::bad_request)?;
    let cursor = q.before.as_deref().filter(|b| !b.is_empty()).map(parse_cursor).transpose()?;
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut filter = JobFilter {
        workspace_id: q.workspace,
        status: q.status,
        kind: q.kind.filter(|k| !k.is_empty()),
        resource,
        principal,
        since: q.since,
        before: cursor.map(|c| c.0),
        before_id: cursor.and_then(|c| c.1),
        limit,
    };
    let limit = limit as usize;
    let mut visible: Vec<Job> = Vec::new();
    let mut read = 0;

    while visible.len() < limit && read < MAX_PAGES * limit {
        let wanted = next_read(limit, limit - visible.len());
        filter.limit = u32::try_from(wanted).unwrap_or(MAX_LIMIT);
        let page = state.store.list_jobs(&filter).await?;
        let full = page.len() == wanted;
        read += page.len();

        if let Some(last) = page.last() {
            (filter.before, filter.before_id) = (Some(last.created_at.0), Some(last.id));
        }

        let allowed = caller.can_many(Action::View, page.iter().map(|j| job_ref(j.id)).collect()).await;
        visible.extend(page.into_iter().zip(allowed).filter(|(_, ok)| *ok).map(|(j, _)| redact_job(j)));

        if !full {
            break;
        }
    }

    visible.truncate(limit);

    Ok(Json(visible))
}

pub async fn get(State(state): State<AdminState>, caller: Caller, Path(id): Path<JobId>) -> ApiResult<Json<Job>> {
    caller.authorize(Action::View, job_ref(id)).await?;
    Ok(Json(redact_job(state.store.get_job(id).await?)))
}

/// A job as the API returns it. Basic-auth hashes of an endpoint's
/// `agent.command` never leave the server, and the output of a read-only
/// container operation is only in the answer of the call that asked for it.
pub(super) fn redact_job(mut j: Job) -> Job {
    if is_container_read(&j.payload)
        && let Some(state) = j.state.as_object_mut()
    {
        state.remove("output");
    }

    if let Some(spec) = j.payload.pointer_mut("/command/spec") {
        let mut wrapper = serde_json::json!({ "spec": spec.take() });
        forge_ingress::endpoints::redact(&mut wrapper);
        *spec = wrapper["spec"].take();
    }

    j
}

/// `GET /jobs/{id}/live`: output streamed by the agent while the job's
/// command runs (`null` when nothing is streaming, and for a read-only
/// container operation: its output is only in the answer of the call).
pub async fn live(
    State(state): State<AdminState>,
    caller: Caller,
    Path(id): Path<JobId>,
) -> ApiResult<Json<serde_json::Value>> {
    caller.authorize(Action::View, job_ref(id)).await?;
    let job = state.store.get_job(id).await?;
    let operation = job.state.get("operation_id").and_then(Value::as_str).filter(|_| !is_container_read(&job.payload));
    let output = operation.and_then(|op| state.hub.live_output(op));

    Ok(Json(serde_json::json!({ "output": output, "status": job.status })))
}

pub async fn steps(
    State(state): State<AdminState>,
    caller: Caller,
    Path(id): Path<JobId>,
) -> ApiResult<Json<Vec<JobStepRecord>>> {
    caller.authorize(Action::View, job_ref(id)).await?;
    Ok(Json(state.store.list_steps(id).await?))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SubmitJob {
    pub kind: String,
    /// Entity reference the job acts on, e.g. `workspace:<id>` or `server:<id>`.
    pub resource: String,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub max_attempts: Option<u32>,
}

/// Generic submission for job kinds that accept direct submission.
const DIRECT_KINDS: [&str; 1] = [forge_nodes::jobs::diagnostics::KIND];

pub async fn submit(
    State(state): State<AdminState>,
    caller: Caller,
    Json(req): Json<SubmitJob>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    if !DIRECT_KINDS.contains(&req.kind.as_str()) {
        return Err(ApiError::bad_request("this job kind cannot be submitted directly"));
    }

    let resource: EntityRef = req.resource.parse().map_err(ApiError::bad_request)?;
    let resolved = state.authz_resolve(&resource).await.map_err(|_| ApiError::not_found("resource not found"))?;
    let workspace_id = std::iter::once(&resolved.entity)
        .chain(resolved.ancestors.iter())
        .find(|e| e.kind == EntityKind::Workspace)
        .and_then(|e| e.id.parse().ok());
    let job = state
        .jobs
        .submit(NewJob {
            kind: req.kind,
            workspace_id,
            resource,
            principal: caller.principal(),
            context: caller.ctx(),
            idempotency_key: req.idempotency_key,
            payload: if req.payload.is_null() { Value::Object(serde_json::Map::new()) } else { req.payload },
            max_attempts: req.max_attempts.unwrap_or(3).clamp(1, 10),
        })
        .await?;

    Ok((StatusCode::ACCEPTED, Json(job)))
}

/// Cancels a queued or running job: the running step stops at once, and an
/// operation still running on a node is stopped there too.
pub async fn cancel(State(state): State<AdminState>, caller: Caller, Path(id): Path<JobId>) -> ApiResult<StatusCode> {
    if state.jobs.cancel(id, caller.principal(), caller.ctx()).await? {
        // The node keeps running a recipe or install unless told: send it a
        // signed cancel for the job's operation (best effort).
        if let Ok(job) = state.store.get_job(id).await
            && let Some(op) = job.state.get("operation_id").and_then(Value::as_str)
            && let Some(server) =
                job.payload.get("server_id").and_then(Value::as_str).and_then(|s| s.parse::<ServerId>().ok())
        {
            let (body, signed) = state.signer.issue(
                &server.to_string(),
                &caller.principal().to_string(),
                forge_proto::Command::CancelAction(forge_proto::messages::CancelAction { operation_id: op.to_owned() }),
                state.clock.now(),
                std::time::Duration::from_secs(120),
            );

            if let Err(e) = state.hub.enqueue(server, &body.operation_id, signed) {
                tracing::warn!(error = %e, job = %id, "could not send the cancel to the node");
            }
        }

        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::new(StatusCode::CONFLICT, crate::error_codes::CONFLICT, "job already finished"))
    }
}

/// `POST /jobs/{id}/retry`: runs a failed or cancelled job again as a new
/// job with the same kind, resource, payload and attempt budget. Needs
/// `job.retry` on the job, `workspace.manage` when someone else started it,
/// and whatever submitting that kind needs; the new job is returned
/// (`202`). `409` for a job that did not fail and was not cancelled, that
/// finished more than 7 days ago, or whose kind is not retryable. Every
/// refusal is audited.
pub async fn retry(
    State(state): State<AdminState>,
    caller: Caller,
    Path(id): Path<JobId>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    caller.authorize(Action::JobRetry, job_ref(id)).await?;

    let job = match state.jobs.retry(id, caller.principal(), caller.ctx()).await {
        Ok(job) => job,
        Err(e @ (DomainError::Denied(_) | DomainError::Conflict(_) | DomainError::StepUpRequired(_))) => {
            caller.audit_denied(audit_actions::JOB_RETRY, &job_ref(id), None, &e.to_string()).await;

            return Err(e.into());
        }
        Err(e) => return Err(e.into()),
    };

    let details = Value::Object(serde_json::Map::from_iter([
        ("kind".to_owned(), Value::from(job.kind.clone())),
        ("job".to_owned(), Value::from(job.id.to_string())),
    ]));
    caller.audit(audit_actions::JOB_RETRY, &job_ref(id), job.workspace_id, details).await;

    Ok((StatusCode::ACCEPTED, Json(redact_job(job))))
}
