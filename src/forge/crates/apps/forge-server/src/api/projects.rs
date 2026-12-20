//! Projects (D-102): the products whose environments are environments. The
//! console calls a project an *Service*; the API keeps `projects`
//! because `/services` already names the services.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::{Environment, Project};
use forge_core::ports::{ProjectRepository, ServiceRepository, TenancyRepository};
use forge_core::*;
use serde::Serialize;
use serde_json::json;

use crate::api::areas::TenancyState;
use crate::auth::Caller;
use crate::auth::Ws;
use crate::error::{ApiError, ApiResult};

pub(crate) fn group_ref(id: ProjectId) -> EntityRef {
    EntityRef::new(EntityKind::Project, id)
}

/// Lower-case letters, digits and dashes, 1-63 characters.
fn valid_project_name(name: &str) -> ApiResult<String> {
    let n = name.trim();
    let ok =
        !n.is_empty() && n.len() <= 63 && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');

    if ok {
        Ok(n.to_owned())
    } else {
        Err(ApiError::bad_request("project name: 1-63 lower-case letters, digits and dashes"))
    }
}

fn valid_description(d: &str) -> String {
    d.trim().chars().take(500).collect()
}

/// An owner: trimmed, up to 100 characters, no control characters; empty
/// is none.
fn valid_owner(o: Option<&str>) -> ApiResult<Option<String>> {
    let o = o.unwrap_or("").trim();
    if o.is_empty() {
        return Ok(None);
    }

    if o.chars().count() > 100 || o.chars().any(char::is_control) {
        return Err(ApiError::bad_request("owner: up to 100 characters"));
    }

    Ok(Some(o.to_owned()))
}

fn name_taken(e: DomainError) -> ApiError {
    match e {
        DomainError::Conflict(_) => ApiError::conflict("this workspace already has a project with that name"),
        e => e.into(),
    }
}

/// One environment of a project, as listed with the group.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct EnvironmentSummary {
    #[schemars(with = "String")]
    pub id: EnvironmentId,
    pub name: String,
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<ClusterId>,
    pub protected: bool,
}

/// A project with its environments and the number of services in them.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ProjectView {
    #[schemars(with = "String")]
    pub id: ProjectId,
    #[schemars(with = "String")]
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub description: String,
    /// Who owns it (free text), or `null`.
    pub owner: Option<String>,
    /// Palette colour name, or `null`.
    #[schemars(with = "Option<String>")]
    pub color: Option<forge_core::model::ProjectColor>,
    #[schemars(with = "i64")]
    pub created_at: Timestamp,
    pub environments: Vec<EnvironmentSummary>,
    /// Services (services) across the group's environments.
    pub service_count: usize,
}

fn summary(ns: &Environment) -> EnvironmentSummary {
    EnvironmentSummary { id: ns.id, name: ns.name.clone(), cluster_id: ns.cluster_id, protected: ns.protected }
}

/// The group with the environments the caller may view and its service count.
async fn view(state: &TenancyState, caller: &Caller, g: Project) -> ApiResult<ProjectView> {
    let mut environments = Vec::new();
    let mut service_count = 0;

    for ns in state.store.list_environments_in_group(g.workspace_id, g.id).await? {
        if !caller.can(Action::View, EntityRef::new(EntityKind::Environment, ns.id)).await {
            continue;
        }

        service_count += state.store.list_services(Some(ns.id)).await?.len();
        environments.push(summary(&ns));
    }

    Ok(ProjectView {
        id: g.id,
        workspace_id: g.workspace_id,
        name: g.name,
        description: g.description,
        owner: g.owner,
        color: g.color,
        created_at: g.created_at,
        environments,
        service_count,
    })
}

/// `GET /projects`: the projects the caller may view, with their environments.
pub async fn list(State(state): State<TenancyState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Vec<ProjectView>>> {
    // Filtered per group, like `GET /environments`: a developer bound to one
    // project sees that group without `view` on the workspace.
    let mut out = Vec::new();

    for g in state.store.list_projects(ws).await? {
        if caller.can(Action::View, group_ref(g.id)).await {
            out.push(view(&state, &caller, g).await?);
        }
    }

    Ok(Json(out))
}

/// `POST /projects`: a new project in the workspace.
pub async fn create(
    State(state): State<TenancyState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::project::CreateProject>,
) -> ApiResult<(StatusCode, Json<ProjectView>)> {
    caller.authorize(Action::WorkspaceManage, EntityRef::new(EntityKind::Workspace, ws)).await?;
    let g = Project {
        id: ProjectId::new(),
        workspace_id: ws,
        name: valid_project_name(&req.name)?,
        description: valid_description(&req.description),
        owner: valid_owner(req.owner.as_deref())?,
        color: req.color,
        created_at: state.clock.now(),
    };
    state.store.create_project(&g).await.map_err(name_taken)?;
    caller
        .audit(forge_core::audit_actions::PROJECT_CREATE, &group_ref(g.id), Some(ws), json!({ "name": g.name }))
        .await;

    Ok((StatusCode::CREATED, Json(view(&state, &caller, g).await?)))
}

/// `GET /projects/{id}`: one project with its environments.
pub async fn get(
    State(state): State<TenancyState>,
    caller: Caller,
    Path(id): Path<ProjectId>,
) -> ApiResult<Json<ProjectView>> {
    caller.authorize(Action::View, group_ref(id)).await?;
    let g = state.store.get_project(id).await?;

    Ok(Json(view(&state, &caller, g).await?))
}

/// `PUT /projects/{id}`: rename or describe a project.
pub async fn update(
    State(state): State<TenancyState>,
    caller: Caller,
    Path(id): Path<ProjectId>,
    Json(req): Json<forge_api_types::project::UpdateProject>,
) -> ApiResult<Json<ProjectView>> {
    caller.authorize(Action::WorkspaceManage, group_ref(id)).await?;
    let mut g = state.store.get_project(id).await?;
    let from = g.name.clone();

    if let Some(n) = &req.name {
        g.name = valid_project_name(n)?;
    }

    if let Some(d) = &req.description {
        g.description = valid_description(d);
    }

    if let Some(o) = &req.owner {
        g.owner = valid_owner(o.as_deref())?;
    }

    if let Some(c) = req.color {
        g.color = c;
    }

    state.store.update_project(&g).await.map_err(name_taken)?;
    caller
        .audit(
            forge_core::audit_actions::PROJECT_UPDATE,
            &group_ref(id),
            Some(g.workspace_id),
            json!({ "from": from, "name": g.name, "owner": g.owner, "color": g.color }),
        )
        .await;

    Ok(Json(view(&state, &caller, g).await?))
}

/// `DELETE /projects/{id}`: remove a project that has no environments.
pub async fn delete(
    State(state): State<TenancyState>,
    caller: Caller,
    Path(id): Path<ProjectId>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::WorkspaceManage, group_ref(id)).await?;
    let g = state.store.get_project(id).await?;
    let envs = state.store.list_environments_in_group(g.workspace_id, id).await?;
    if !envs.is_empty() {
        let names: Vec<&str> = envs.iter().map(|n| n.name.as_str()).collect();
        return Err(ApiError::conflict(format!(
            "delete or detach this project's environments first: {}",
            names.join(", ")
        )));
    }

    state.store.delete_project(id).await?;
    caller
        .audit(
            forge_core::audit_actions::PROJECT_DELETE,
            &group_ref(id),
            Some(g.workspace_id),
            json!({ "name": g.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_lower_case_slugs() {
        assert_eq!(valid_project_name(" shop-2 ").ok().as_deref(), Some("shop-2"));

        for bad in ["", "Shop", "shop_2", "shop 2", "a.b", &"x".repeat(64)] {
            assert!(valid_project_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn owners_are_short_free_text_and_empty_clears() {
        assert_eq!(valid_owner(Some(" web team ")).ok(), Some(Some("web team".to_owned())));
        assert_eq!(valid_owner(Some("")).ok(), Some(None));
        assert_eq!(valid_owner(None).ok(), Some(None));
        assert!(valid_owner(Some(&"x".repeat(101))).is_err());
    }
}
