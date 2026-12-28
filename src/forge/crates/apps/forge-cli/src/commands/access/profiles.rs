//! `forge access catalog|profiles|assignments`.

use clap::Subcommand;
use forge_api_types::access::{Duplicate, NewProfile, Publish};
use reqwest::Method;
use serde_json::{Value, json};

use super::{group_id, profile_id, scope, show, user_key};
use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm, confirm_delete};

#[derive(Subcommand, Debug)]
pub enum ProfilesCmd {
    /// Every access profile with its actions (built-ins first).
    List,
    /// One profile and every revision.
    Show {
        /// Profile id or name.
        profile: String,
    },
    /// Create a profile from a list of actions (`forge access catalog`).
    Create {
        name: String,
        /// An action; repeat for each (`--action view --action audit.read`).
        #[arg(long = "action", required = true)]
        actions: Vec<String>,
        #[arg(long, default_value = "")]
        description: String,
    },
    /// Publish a new revision with these actions; every assignment moves to it.
    Publish {
        /// Profile id or name.
        profile: String,
        /// The full new action list; repeat for each.
        #[arg(long = "action", required = true)]
        actions: Vec<String>,
        /// Show the impact only: added and removed actions, assignments, users,
        /// and scopes where you lack an added action.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Copy a profile (built-ins too) into a new, editable one.
    Duplicate {
        /// Profile id or name.
        profile: String,
        /// Name of the copy.
        name: String,
    },
    /// Archive a profile: its assignments stop granting at once.
    Archive {
        /// Profile id or name.
        profile: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum AssignmentsCmd {
    /// Assignments at scopes you manage, and your own.
    List,
    /// Give a user, service account or group a profile at a scope.
    Add {
        /// Username, email or id (`svc-<name>` for a service account); with
        /// `--group`, a group name or id.
        user: String,
        /// Profile id or name.
        profile: String,
        /// `workspace:<id>`, `cluster:<id|name>`, `project:<id>`, `environment:<id>`, `server:<id|name>` or `service:<id>`.
        scope: String,
        /// Stop granting after this many minutes (1–525600); default never.
        #[arg(long)]
        expires_in_minutes: Option<u32>,
        #[command(flatten)]
        window: Box<super::WindowArgs>,
        /// The first argument names a group: every member gets the profile.
        #[arg(long)]
        group: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Remove an assignment (no MFA needed).
    Remove {
        /// Assignment id.
        assignment: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn catalog(g: &Global, api: &mut Api) -> Result<()> {
    let v = api.get("/api/v1/access/catalog").await?;
    show(g, &v["actions"], Some(&[("ACTION", "/action"), ("MFA", "/mfa"), ("ROLES", "/roles")]))
}

pub async fn profiles(g: &Global, api: &mut Api, cmd: ProfilesCmd) -> Result<()> {
    match cmd {
        ProfilesCmd::List => {
            let v = api.get("/api/v1/access/profiles").await?;
            show(
                g,
                &v,
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("BUILTIN", "/builtin"),
                    ("REV", "/revision"),
                    ("ARCHIVED", "/archived_at"),
                    ("ACTIONS", "/actions"),
                ]),
            )
        }
        ProfilesCmd::Show { profile } => {
            let id = profile_id(api, &profile).await?;
            let v = api.get(&format!("/api/v1/access/profiles/{}", enc(&id))).await?;
            show(g, &v, None)
        }
        ProfilesCmd::Create { name, actions, description } => {
            let v = api.post("/api/v1/access/profiles", &profile_body(name, description, actions)?).await?;
            show(g, &v, None)
        }
        ProfilesCmd::Publish { profile, actions, dry_run, yes } => {
            let id = profile_id(api, &profile).await?;
            let current = api.get(&format!("/api/v1/access/profiles/{}", enc(&id))).await?;
            let body = publish_body(actions, &current)?;
            let url = format!("/api/v1/access/profiles/{}", enc(&id));

            if dry_run {
                let v = api.call(Method::PUT, &format!("{url}?dry_run=true"), Some(&body)).await?;
                return show(g, &v, None);
            }

            confirm(g, yes, &format!("Publish a new revision of {profile}? Every assignment of it changes at once."))?;
            let v = api.call(Method::PUT, &url, Some(&body)).await?;
            show(g, &v, None)
        }
        ProfilesCmd::Duplicate { profile, name } => {
            let id = profile_id(api, &profile).await?;
            let v =
                api.post(&format!("/api/v1/access/profiles/{}/duplicate", enc(&id)), &duplicate_body(name)?).await?;
            show(g, &v, None)
        }
        ProfilesCmd::Archive { profile, yes } => {
            let id = profile_id(api, &profile).await?;
            confirm(g, yes, &format!("Archive {profile}? Its assignments stop granting at once."))?;
            let v = api.call(Method::DELETE, &format!("/api/v1/access/profiles/{}", enc(&id)), None).await?;
            show(g, &v, None)
        }
    }
}

/// The body of `POST /api/v1/access/profiles`.
pub(super) fn profile_body(name: String, description: String, actions: Vec<String>) -> Result<Value> {
    Ok(serde_json::to_value(NewProfile { name, description, actions })?)
}

/// The body of `PUT /api/v1/access/profiles/{id}`: the new actions, based on
/// the revision in `current` (the profile as the server returned it).
pub(super) fn publish_body(actions: Vec<String>, current: &Value) -> Result<Value> {
    let expected_revision = current["revision"]
        .as_u64()
        .and_then(|r| u32::try_from(r).ok())
        .ok_or_else(|| CliError::new(Exit::General, "the server returned no profile revision"))?;

    Ok(serde_json::to_value(Publish { actions, expected_revision })?)
}

/// The body of `POST /api/v1/access/profiles/{id}/duplicate`.
pub(super) fn duplicate_body(name: String) -> Result<Value> {
    Ok(serde_json::to_value(Duplicate { name })?)
}

pub async fn assignments(g: &Global, api: &mut Api, cmd: AssignmentsCmd) -> Result<()> {
    match cmd {
        AssignmentsCmd::List => {
            let v = api.get("/api/v1/access/assignments").await?;
            show(
                g,
                &v,
                Some(&[
                    ("ID", "/id"),
                    ("USER", "/user_id"),
                    ("GROUP", "/group_id"),
                    ("PROFILE", "/profile_id"),
                    ("KIND", "/scope/kind"),
                    ("SCOPE", "/scope/id"),
                    ("EXPIRES", "/expires_at"),
                    ("WINDOW", "/window/name"),
                    ("OPEN", "/window_status/open"),
                ]),
            )
        }
        AssignmentsCmd::Add { user, profile, scope: s, expires_in_minutes, window, group, yes } => {
            let window = window.read()?;
            let pid = profile_id(api, &profile).await?;
            let s = scope(api, s).await?;
            let who = if group { format!("every member of group {user}") } else { user.clone() };
            confirm(g, yes, &format!("Give {who} the profile {profile} at {s}?"))?;
            let mut body = json!({ "profile_id": pid, "scope": s, "expires_in_minutes": expires_in_minutes });

            if let Some(w) = window {
                body["window"] = serde_json::to_value(w)?;
            }

            if group {
                body["group_id"] = json!(group_id(api, &user).await?);
            } else {
                body[user_key(&user)] = json!(user);
            }

            let v = api.post("/api/v1/access/assignments", &body).await?;
            show(g, &v, None)
        }
        AssignmentsCmd::Remove { assignment, yes } => {
            let (what, expected) = match super::lookups::assignment(api, &assignment).await? {
                Some(n) => (format!("Take the profile {} away from {}?", n.what, n.who), n.who),
                None => (format!("Remove assignment {assignment}?"), assignment.clone()),
            };

            confirm_delete(g, &DeletePrompt { what: &what, expected: &expected, yes })?;
            let v = api.call(Method::DELETE, &format!("/api/v1/access/assignments/{}", enc(&assignment)), None).await?;
            show(g, &v, None)
        }
    }
}
