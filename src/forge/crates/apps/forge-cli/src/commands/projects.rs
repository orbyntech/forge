//! `forge projects`: the console's *Projects* (D-102).
//!
//! A project groups environments; the services that run in them are
//! `forge services`. The API serves projects at `/api/v1/projects`.

use clap::Subcommand;
use forge_api_types::project::{CreateProject, UpdateProject};
use forge_core::model::ProjectColor;
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::{self, Col};
use crate::support::lookup::{enc, pick};
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

const BASE: &str = "/api/v1/projects";

const COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("ENVIRONMENTS", "/environment_names"),
    ("SERVICES", "/service_count"),
    ("OWNER", "/owner"),
    ("COLOR", "/color"),
    ("DESCRIPTION", "/description"),
];

#[derive(Subcommand, Debug)]
pub enum ProjectsCmd {
    /// Projects you can see, with their environments and service counts.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One project with its environments.
    #[command(alias = "get")]
    Show {
        /// The project (id or name).
        project: String,
    },
    /// Create a project. Add environments with `forge environments create
    /// --project <project>`, then services with `forge services create`.
    Create {
        /// Name: 1-63 lower-case letters, digits and dashes; unique in the workspace.
        name: String,
        /// What the project is, for people (at most 500 characters).
        #[arg(long, default_value = "")]
        description: String,
        /// Who owns it (a team or a person), free text up to 100 characters.
        #[arg(long)]
        owner: Option<String>,
        /// Colour in the console: blue, teal, green, violet, indigo, orange, amber or red.
        /// (`--color` is the global output-colour flag.)
        #[arg(long, value_parser = parse_color)]
        project_color: Option<ProjectColor>,
    },
    /// Rename a project or change its description, owner or colour.
    Update {
        /// The project (id or name).
        project: String,
        /// New name: 1-63 lower-case letters, digits and dashes.
        #[arg(long)]
        name: Option<String>,
        /// New description (an empty string clears it).
        #[arg(long)]
        description: Option<String>,
        /// New owner (free text, up to 100 characters).
        #[arg(long, conflicts_with = "clear_owner")]
        owner: Option<String>,
        /// Remove the owner.
        #[arg(long)]
        clear_owner: bool,
        /// New colour: blue, teal, green, violet, indigo, orange, amber or red.
        #[arg(long, value_parser = parse_color, conflicts_with = "clear_project_color")]
        project_color: Option<ProjectColor>,
        /// Remove the colour (the console then picks one from the name).
        #[arg(long)]
        clear_project_color: bool,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Delete a project that has no environments left.
    Delete {
        /// The project (id or name).
        project: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

/// The project `needle` names (id or name) among `all`.
fn find(all: &Value, needle: &str) -> Result<Value> {
    pick(all, &["name"], "project", needle)
}

/// A list row: the group plus its environment names as one cell.
fn row(group: &Value) -> Value {
    let mut r = group.clone();
    let names: Vec<&str> =
        group["environments"].as_array().into_iter().flatten().filter_map(|e| e["name"].as_str()).collect();
    r["environment_names"] = json!(if names.is_empty() { "-".to_owned() } else { names.join(", ") });

    r
}

/// A palette colour for `--project-color`.
fn parse_color(s: &str) -> std::result::Result<ProjectColor, forge_core::DomainError> {
    s.trim().to_ascii_lowercase().parse::<ProjectColor>()
}

/// `Some(None)` to clear, `Some(Some(v))` to set, `None` to leave alone.
fn change<T>(value: Option<T>, clear: bool) -> Option<Option<T>> {
    if clear { Some(None) } else { value.map(Some) }
}

/// The body of `forge projects update`: only the fields that were given.
fn update_body(change: UpdateProject) -> Result<Value> {
    if change == UpdateProject::default() {
        return Err(CliError::usage(
            "pass --name, --description, --owner, --clear-owner, --project-color and/or --clear-project-color",
        ));
    }

    Ok(serde_json::to_value(change)?)
}

async fn resolve(api: &mut Api, needle: &str) -> Result<Value> {
    find(&api.get(BASE).await?, needle)
}

pub async fn run(g: &Global, cmd: ProjectsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ProjectsCmd::List { paging } => {
            let v = api.get(BASE).await?;
            let rows: Vec<Value> = v.as_array().into_iter().flatten().map(row).collect();
            out::list(g.output, rows, Some(COLS), paging.into(), out::Total::Rows);
            Ok(())
        }
        ProjectsCmd::Show { project } => {
            let a = resolve(&mut api, &project).await?;
            out::result(g.output, &a, None);
            Ok(())
        }
        ProjectsCmd::Create { name, description, owner, project_color } => {
            let v = api.post_json(BASE, &CreateProject { name, description, owner, color: project_color }).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
        ProjectsCmd::Update {
            project,
            name,
            description,
            owner,
            clear_owner,
            project_color,
            clear_project_color,
            yes,
        } => {
            let body = update_body(UpdateProject {
                name,
                description,
                owner: change(owner, clear_owner),
                color: change(project_color, clear_project_color),
            })?;
            let a = resolve(&mut api, &project).await?;
            let id = a["id"].as_str().unwrap_or_default();
            confirm(g, yes, &format!("Update project {} on {}?", a["name"].as_str().unwrap_or(&project), t.server))?;
            let v = api.call(Method::PUT, &format!("{BASE}/{}", enc(id)), Some(&body)).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
        ProjectsCmd::Delete { project, yes } => {
            let a = resolve(&mut api, &project).await?;
            let id = a["id"].as_str().unwrap_or_default();
            let name = a["name"].as_str().unwrap_or(&project).to_owned();
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Delete project {name} on {}?", t.server), expected: &name, yes },
            )?;
            api.call(Method::DELETE, &format!("{BASE}/{}", enc(id)), None).await?;
            out::result(g.output, &json!({ "deleted": id, "name": name }), None);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::error::Exit;
    use crate::{Cli, Cmd};

    fn parse(args: &[&str]) -> ProjectsCmd {
        match Cli::try_parse_from(args).map(|c| c.cmd) {
            Ok(Cmd::Projects(c)) => c,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn create_and_update_parse_their_flags() {
        let ProjectsCmd::Create { name, description, owner, project_color } = parse(&[
            "forge",
            "projects",
            "create",
            "shop",
            "--description",
            "Web shop",
            "--owner",
            "web team",
            "--project-color",
            "Teal",
        ]) else {
            panic!("create")
        };

        assert_eq!((name.as_str(), description.as_str()), ("shop", "Web shop"));
        assert_eq!((owner.as_deref(), project_color), (Some("web team"), Some(ProjectColor::Teal)));

        let ProjectsCmd::Update { project, name, description, clear_project_color, yes, .. } =
            parse(&["forge", "projects", "update", "shop", "--name", "store", "--clear-project-color", "--yes"])
        else {
            panic!("update")
        };

        assert_eq!((project.as_str(), name.as_deref(), description, yes), ("shop", Some("store"), None, true));
        assert!(clear_project_color);
        assert!(Cli::try_parse_from(["forge", "projects", "create", "shop", "--project-color", "pink"]).is_err());

        // `--color` stays the global output-colour flag.
        let colored = parse(&["forge", "--color", "never", "projects", "create", "shop", "--project-color", "red"]);
        assert!(matches!(colored, ProjectsCmd::Create { project_color: Some(ProjectColor::Red), .. }));
        assert!(Cli::try_parse_from(["forge", "projects", "update", "shop", "--owner", "x", "--clear-owner"]).is_err());

        // `get` stays an alias of `show`.
        assert!(matches!(parse(&["forge", "projects", "get", "shop"]), ProjectsCmd::Show { .. }));
    }

    #[test]
    fn update_sends_only_what_was_given() {
        let name = UpdateProject { name: Some("store".into()), ..UpdateProject::default() };
        let description = UpdateProject { description: Some(String::new()), ..UpdateProject::default() };
        let cleared = UpdateProject { owner: change(None, true), ..UpdateProject::default() };
        let colour = UpdateProject { color: change(Some(ProjectColor::Red), false), ..UpdateProject::default() };

        assert_eq!(update_body(name).ok(), Some(json!({ "name": "store" })));
        assert_eq!(update_body(description).ok(), Some(json!({ "description": "" })));
        assert_eq!(update_body(cleared).ok(), Some(json!({ "owner": null })));
        assert_eq!(update_body(colour).ok(), Some(json!({ "color": "red" })));
        assert_eq!(update_body(UpdateProject::default()).map_err(|e| e.exit).err(), Some(Exit::Usage));
    }

    #[test]
    fn projects_resolve_by_id_or_name_and_rows_name_environments() {
        let all = json!([
            { "id": "g1", "name": "shop", "environments": [{ "name": "shop-prod" }, { "name": "shop-uat" }] },
            { "id": "g2", "name": "billing", "environments": [] },
        ]);
        assert_eq!(find(&all, "shop").ok().map(|a| a["id"].clone()), Some(json!("g1")));
        assert_eq!(find(&all, "g2").ok().map(|a| a["name"].clone()), Some(json!("billing")));
        assert_eq!(find(&all, "nope").map_err(|e| e.exit).err(), Some(Exit::NotFound));
        assert_eq!(row(&all[0])["environment_names"], "shop-prod, shop-uat");
        assert_eq!(row(&all[1])["environment_names"], "-");
    }
}
