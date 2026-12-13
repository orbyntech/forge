//! `forge auth`: sign-in, sign-out and the session.

use std::time::Duration;

use clap::Subcommand;
use serde_json::json;

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::Format;
use crate::{Global, connect, creds, ctx, login, target};

use crate::support::*;

#[derive(Subcommand, Debug)]
pub enum AuthCmd {
    /// Sign in with your browser (password, MFA, passkeys and SSO happen there).
    Login {
        /// How long to wait for the sign-in.
        #[arg(long, default_value_t = 600)]
        timeout_secs: u64,
        /// Sign in from another device: print a URL and a code to approve in
        /// the console (for SSH sessions and machines without a browser).
        #[arg(long)]
        device: bool,
    },
    /// Verify a one-time code so this session may run MFA-protected actions.
    StepUp {
        /// The code from your authenticator app; prompted for when omitted.
        #[arg(long)]
        code: Option<String>,
    },
    /// Sign out: revoke the session on the server and forget it locally.
    Logout,
    /// Show whether you are signed in.
    Status,
    /// The signed-in user, roles and MFA state.
    Whoami,
    /// Your browser and app sessions on the server: list them, or sign one out.
    #[command(subcommand)]
    Sessions(crate::commands::auth_sessions::AuthSessionsCmd),
}

pub async fn auth(g: &Global, cmd: AuthCmd) -> Result<()> {
    match cmd {
        AuthCmd::Sessions(s) => crate::commands::auth_sessions::run(g, s).await,
        AuthCmd::StepUp { code } => {
            if g.token.is_some() {
                return Err(CliError::usage(
                    "FORGE_TOKEN cannot be stepped up: sign in with a context (`forge auth login`), then run `forge auth step-up`",
                )
                .with_code("step_up_needs_context"));
            }

            let t = target(g)?;
            let mut api = connect(g, &t).await?;

            let code = match code {
                Some(c) => c,
                None => crate::api::prompt_code(g.non_interactive)?,
            };

            let v = api.step_up(&code).await?;
            show(g, &v, None)
        }
        AuthCmd::Login { timeout_secs, device } => {
            if g.non_interactive {
                return Err(CliError::usage("interactive sign-in is disabled by --non-interactive; use FORGE_TOKEN"));
            }

            let t = target(g)?;
            let name = t
                .context
                .clone()
                .ok_or_else(|| CliError::usage("sign-in needs a context: forge contexts add <name> --server <url>"))?;
            let timeout = Duration::from_secs(timeout_secs);

            let tokens = if device {
                login::device(&t.server, t.ca_file.as_deref(), timeout).await?
            } else {
                login::browser(&t.server, t.ca_file.as_deref(), timeout).await?
            };

            let mut api = Api::with_context(t.server.clone(), t.ca_file.as_deref(), name.clone(), tokens.clone())?;
            let me = api.get("/api/v1/me").await?;
            let ws = api.get("/api/v1/workspace").await?;
            let instance = ws["id"].as_str().map(str::to_owned);
            if let (Some(recorded), Some(now)) = (&t.instance_id, &instance)
                && recorded != now
            {
                let _ = api.logout().await;
                return Err(CliError::new(
                    Exit::Conflict,
                    format!("{} is now a different deployment (workspace {now}, expected {recorded}); login discarded. If this is intended, remove and re-add the context.", t.server),
                )
                .with_code("instance_mismatch"));
            }

            let store = creds::save(&name, &tokens)?;
            let user = me["user"]["username"].as_str().or(me["user"]["email"].as_str()).map(str::to_owned);
            ctx::Config::update(|c| {
                if let Some(e) = c.contexts.get_mut(&name) {
                    e.instance_id = instance.clone();
                    e.user = user.clone();
                }

                Ok(())
            })?;
            let stored = if store == creds::Store::Keyring { "OS credential store" } else { "owner-only file" };
            crate::errln!("Signed in to `{name}` as {} (token kept in the {stored}).", user.as_deref().unwrap_or("?"));
            show(g, &json!({ "context": name, "user": user, "instance_id": instance, "mfa": me["mfa"] }), None)
        }
        AuthCmd::Logout => {
            let t = target(g)?;
            let name = t.context.clone().ok_or_else(|| CliError::usage("no context selected"))?;
            let revoked = match creds::for_server(&name, &t.server)? {
                Some(tokens) => Api::with_context(t.server.clone(), t.ca_file.as_deref(), name.clone(), tokens)?
                    .logout()
                    .await
                    .is_ok(),
                None => false,
            };

            creds::delete(&name)?;
            ctx::Config::update(|c| {
                if let Some(e) = c.contexts.get_mut(&name) {
                    e.user = None;
                }

                Ok(())
            })?;
            show(g, &json!({ "context": name, "server_session_revoked": revoked }), None)
        }
        AuthCmd::Status => {
            let t = target(g)?;
            let signed_in = match &t.context {
                Some(n) => creds::for_server(n, &t.server)?.is_some(),
                None => g.token.is_some(),
            };

            let v = json!({ "context": t.context, "server": t.server, "instance_id": t.instance_id, "signed_in": signed_in });

            if !signed_in {
                // One document per run: the error alone (exit 3).
                let where_ = t.context.as_deref().unwrap_or(&t.server);
                return Err(CliError::auth(format!("not signed in to `{where_}`")).with_code("not_signed_in"));
            }

            show(g, &v, None)
        }
        AuthCmd::Whoami => {
            let t = target(g)?;
            let mut api = connect(g, &t).await?;
            let me = api.get("/api/v1/me").await?;

            if g.output == Format::Table {
                let u = &me["user"];
                crate::outln!("user      {}", u["username"].as_str().or(u["email"].as_str()).unwrap_or("?"));
                crate::outln!("name      {}", u["display_name"].as_str().unwrap_or("-"));
                crate::outln!("email     {}", u["email"].as_str().unwrap_or("-"));
                crate::outln!("mfa       {}", if me["mfa"] == true { "verified" } else { "not verified" });

                for b in me["bindings"].as_array().into_iter().flatten() {
                    crate::outln!(
                        "role      {} on {}",
                        b["role"].as_str().unwrap_or("?"),
                        // `{kind, id}` (or a plain string from older servers).
                        b["scope"].as_str().map_or_else(
                            || format!(
                                "{}:{}",
                                b["scope"]["kind"].as_str().unwrap_or("?"),
                                b["scope"]["id"].as_str().unwrap_or("?")
                            ),
                            str::to_owned
                        )
                    );
                }

                return Ok(());
            }

            show(g, &me, None)
        }
    }
}
