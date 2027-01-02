//! `forge auth`: sign-in, sign-out and the session.

use std::time::Duration;

use clap::Subcommand;
use serde_json::json;

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::Format;
use crate::{Global, connect, creds, ctx, login, password_login, target};

use crate::support::*;

#[derive(Subcommand, Debug)]
pub enum AuthCmd {
    /// Sign in with your browser (password, MFA, passkeys and SSO happen
    /// there), from another device, or with a password on standard input.
    Login {
        /// How long to wait for the sign-in.
        #[arg(long, default_value_t = 600)]
        timeout_secs: u64,
        /// Sign in from another device: print a URL and a code to approve in
        /// the console (for SSH sessions and machines without a browser).
        #[arg(long, conflicts_with = "username")]
        device: bool,
        /// Sign in headless as this user (username or email); needs
        /// --password-stdin.
        #[arg(long, requires = "password_stdin")]
        username: Option<String>,
        /// Read the password from the first line of standard input (scripts).
        #[arg(long, requires = "username")]
        password_stdin: bool,
        /// One-time code from the authenticator app, for an account with MFA.
        #[arg(long, requires = "password_stdin", conflicts_with = "totp_stdin")]
        totp: Option<String>,
        /// Read the one-time code from the second line of standard input.
        #[arg(long, requires = "password_stdin")]
        totp_stdin: bool,
    },
    /// Verify a one-time code, or a passkey in the browser, so this session
    /// may run MFA-protected actions.
    StepUp {
        /// The code from your authenticator app; prompted for when omitted.
        #[arg(long)]
        code: Option<String>,
        /// Verify in your browser on this machine instead, with a passkey
        /// or a code.
        #[arg(long, conflicts_with = "code")]
        browser: bool,
        /// How long to wait for the browser.
        #[arg(long, default_value_t = 600, requires = "browser")]
        timeout_secs: u64,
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

/// The password (and code) for `--password-stdin` from standard input,
/// which must be a pipe or a file: typed on a terminal it would echo.
fn read_password_login(
    username: String,
    totp: Option<String>,
    totp_stdin: bool,
) -> Result<password_login::Credentials> {
    use std::io::IsTerminal;

    if username.trim().is_empty() {
        return Err(CliError::usage("--username is empty"));
    }

    let stdin = std::io::stdin();

    if stdin.is_terminal() {
        return Err(CliError::usage(
            "--password-stdin reads a pipe or a file, not a terminal: `forge auth login --username <user> --password-stdin < password-file`; to type it, use `forge auth login`",
        ));
    }

    let (password, totp) = password_login::read_secrets(&mut stdin.lock(), totp_stdin, totp)?;

    Ok(password_login::Credentials { username, password, totp })
}

pub async fn auth(g: &Global, cmd: AuthCmd) -> Result<()> {
    match cmd {
        AuthCmd::Sessions(s) => crate::commands::auth_sessions::run(g, s).await,
        AuthCmd::StepUp { code, browser, timeout_secs } => {
            if g.token.is_some() {
                return Err(CliError::usage(
                    "FORGE_TOKEN cannot be stepped up: sign in with a context (`forge auth login`), then run `forge auth step-up`",
                )
                .with_code("step_up_needs_context"));
            }

            let t = target(g)?;
            let mut api = connect(g, &t).await?;

            if browser {
                if g.non_interactive {
                    return Err(CliError::usage("--browser needs a person; it cannot be used with --non-interactive"));
                }

                let v = crate::commands::auth_browser::step_up(&t, api, Duration::from_secs(timeout_secs)).await?;

                return show(g, &v, None);
            }

            let code = match code {
                Some(c) => c,
                None => crate::api::prompt_code(g.non_interactive)?,
            };

            let v = api.step_up(&code).await?;
            show(g, &v, None)
        }
        AuthCmd::Login { timeout_secs, device, username, password_stdin: _, totp, totp_stdin } => {
            // Password sign-in reads standard input and needs no person.
            if g.non_interactive && username.is_none() {
                return Err(CliError::usage(
                    "interactive sign-in is disabled by --non-interactive; use FORGE_TOKEN or --username with --password-stdin",
                ));
            }

            let t = target(g)?;
            let name = t
                .context
                .clone()
                .ok_or_else(|| CliError::usage("sign-in needs a context: forge contexts add <name> --server <url>"))?;
            let timeout = Duration::from_secs(timeout_secs);

            let tokens = if let Some(username) = username {
                let creds = read_password_login(username, totp, totp_stdin)?;
                password_login::password(&t.server, t.ca_file.as_deref(), &creds).await?
            } else if device {
                login::device(&t.server, t.ca_file.as_deref(), timeout).await?
            } else {
                login::browser(&t.server, t.ca_file.as_deref(), timeout, login::Ask::SignIn).await?
            };

            let mut api = Api::with_context(t.server.clone(), t.ca_file.as_deref(), name.clone(), tokens.clone())?;
            let me = api.get("/api/v1/me").await?;

            // Somebody without a role cannot see the workspace; they are signed
            // in all the same.
            let instance = match api.get("/api/v1/workspace").await {
                Ok(ws) => ws["id"].as_str().map(str::to_owned),
                Err(e) if e.exit == Exit::Denied => None,
                Err(e) => return Err(e),
            };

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
                    e.instance_id = instance.clone().or(e.instance_id.take());
                    e.user = user.clone();
                }

                Ok(())
            })?;
            let stored = if store == creds::Store::Keyring { "OS credential store" } else { "owner-only file" };
            crate::errln!("Signed in to `{name}` as {} (token kept in the {stored}).", user.as_deref().unwrap_or("?"));

            if instance.is_none() {
                crate::errln!("This account has no access yet. Ask an administrator for a role.");
            }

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
