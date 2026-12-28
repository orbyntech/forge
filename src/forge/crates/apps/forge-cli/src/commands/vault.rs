//! `forge vault`.

use clap::Subcommand;
use reqwest::Method;
use serde_json::json;

use crate::error::Result;
use crate::out::{self};
use crate::support::{DeletePrompt, confirm_delete};
use crate::{Global, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum VaultCmd {
    /// Vault items (names and usernames; never passwords).
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Store a password, read from stdin.
    Add {
        name: String,
        #[arg(long, default_value = "")]
        username: String,
        #[arg(long, default_value = "")]
        url: String,
        #[arg(long, default_value = "")]
        notes: String,
        /// Read the password from stdin (required).
        #[arg(long, required = true)]
        password_stdin: bool,
    },
    /// Change an item; with --password-stdin the password is rotated.
    Update {
        item: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long)]
        password_stdin: bool,
    },
    /// Print an item's password (platform admin, MFA; never with an API key).
    Reveal { item: String },
    /// Delete an item.
    Delete {
        item: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn vault(g: &Global, cmd: VaultCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let base = "/api/v1/vault/items";

    match cmd {
        VaultCmd::List { paging } => {
            let v = api.get(base).await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("USERNAME", "/username"),
                    ("URL", "/url"),
                    ("UPDATED", "/updated_at"),
                ]),
                paging,
            );
            Ok(())
        }
        VaultCmd::Add { name, username, url, notes, password_stdin: _ } => {
            let password = secret_from_stdin("password")?;
            let body = json!({ "name": name, "username": username, "url": url, "notes": notes, "password": password });
            show(g, &api.post(base, &body).await?, None)
        }
        VaultCmd::Update { item, name, username, url, notes, password_stdin } => {
            let cur = resolve(&mut api, base, "", &["name"], "vault item", &item).await?;
            let password = if password_stdin { Some(secret_from_stdin("password")?) } else { None };
            let pick = |new: Option<String>, key: &str| {
                new.unwrap_or_else(|| cur[key].as_str().unwrap_or_default().to_owned())
            };
            let body = json!({
                "name": pick(name, "name"),
                "username": pick(username, "username"),
                "url": pick(url, "url"),
                "notes": pick(notes, "notes"),
                "password": password,
                // Unchanged: an update without them would clear them (object
                // store keys find their vault item by its tags).
                "tags": cur["tags"].clone(),
                "links": cur["links"].as_array().into_iter().flatten()
                    .map(|l| json!({ "kind": l["kind"], "id": l["id"] }))
                    .collect::<Vec<_>>(),
            });
            show(g, &api.call(Method::PUT, &format!("{base}/{}", id_of(&cur)), Some(&body)).await?, None)
        }
        VaultCmd::Reveal { item } => {
            let id = id_of(&resolve(&mut api, base, "", &["name"], "vault item", &item).await?);
            let v = api.post(&format!("{base}/{id}/reveal"), &json!({})).await?;
            crate::history::capture::sensitive();

            match (g.output, v["password"].as_str()) {
                (out::Format::Table, Some(p)) => {
                    crate::outln!("{p}");
                    Ok(())
                }
                _ => show(g, &v, None),
            }
        }
        VaultCmd::Delete { item, yes } => {
            let found = resolve(&mut api, base, "", &["name"], "vault item", &item).await?;
            let id = id_of(&found);
            let name = found["name"].as_str().unwrap_or(&item);
            confirm_delete(g, &DeletePrompt { what: &format!("Delete vault item {name}?"), expected: name, yes })?;
            show(g, &api.call(Method::DELETE, &format!("{base}/{id}"), None).await?, None)
        }
    }
}
