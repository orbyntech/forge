//! `forge-server` command line.

#![allow(
    clippy::fn_params_excessive_bools,
    reason = "debt: functions with two or more bool parameters; refactor plan step C5 (R5) replaces them with option structs or enums"
)]

use std::io::BufRead;

use clap::Parser;
use forge_server::{App, ServerConfig, Services, bootstrap};

mod cli;

use cli::*;

fn init_logging(json: bool, stderr: bool) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into());

    if stderr {
        // Commands whose stdout is read by scripts (`enroll-token`) log to stderr.
        let builder = tracing_subscriber::fmt().with_ansi(false).with_env_filter(filter).with_writer(std::io::stderr);

        if json {
            builder.json().init();
        } else {
            builder.init();
        }

        return;
    }

    // No colour codes in journald or redirected logs.
    let builder = tracing_subscriber::fmt()
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .with_env_filter(filter);

    if json {
        builder.json().init();
    } else {
        builder.init();
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Files the server creates (database, WAL, backups, keys) are owner-only.
    forge_server::perms::owner_only_umask();

    // Before an update can rename the running file (`*.prev`).
    forge_server::update::remember_install_path();
    let cli = Cli::parse();
    init_logging(cli.json_logs, matches!(cli.command, Some(Cmd::EnrollToken { .. } | Cmd::CheckMigrations)));
    let config = ServerConfig::load(cli.config.as_deref())?;

    match cli.command.unwrap_or(Cmd::Serve) {
        Cmd::Serve => {
            // A freshly installed update that keeps failing is rolled back here.
            forge_server::update::startup_guard(&config.data_dir, &config.agent_dist_dir());
            let data_dir = config.data_dir.clone();

            // Off is the default: MFA is each user's choice and guards their
            // sign-in. `forge-server mfa on` opts in to guarded actions.
            let mfa_required = config.mfa_required();
            tracing::info!(required_for_guarded_actions = mfa_required, "MFA policy");
            let app = App::start(config).await?;
            tracing::info!(api = %app.api_addr, agents = %app.agent_addr, version = forge_server::VERSION, "Orbyn Forge control plane started");

            if let Some((old, new)) = forge_identity::mfa_config::changed_since_last_start(&data_dir, mfa_required) {
                let name = |v: bool| if v { "required" } else { "off" };
                tracing::info!(old = old.map(name), new = name(new), "MFA setting");
                app.state
                    .audit_system(
                        forge_core::audit_actions::CONFIG_MFA,
                        serde_json::json!({ "old": old.map(name), "new": name(new) }),
                    )
                    .await;
            }

            if let Some(a) = forge_server::update::mark_serving(&data_dir) {
                tracing::info!(from = %a.from, to = %a.to, "update completed");
                app.state
                    .audit_system(
                        forge_core::audit_actions::SYSTEM_UPDATE_COMPLETED,
                        serde_json::json!({ "from": a.from, "to": a.to, "backup": a.backup }),
                    )
                    .await;

                // Agents follow the server when the update asked for it.
                forge_server::api::system_update::start_agent_follow_up(&app.state.admin, &a);
            } else if let Some(a) = forge_server::update::detect_stale_restart(&data_dir) {
                tracing::error!(from = %a.from, to = %a.to, "update installed, but the server restarted into the old version");
                app.state
                    .audit_system(
                        forge_core::audit_actions::SYSTEM_UPDATE_FAILED,
                        serde_json::json!({ "from": a.from, "to": a.to, "reason": "restarted into the old version" }),
                    )
                    .await;
            }

            // An update restart needs a known install path; without one the
            // server keeps serving and the update is marked failed.
            let restart = loop {
                let wants_restart = tokio::select! {
                    () = shutdown_signal() => false,
                    () = forge_server::update::restart_signal().notified() => true,
                };

                if !wants_restart {
                    break None;
                }

                match forge_server::update::restart_target() {
                    Ok(exe) => break Some(exe),
                    Err(e) => {
                        tracing::error!(error = %e, "update installed, but the server cannot restart itself");
                        app.state
                            .audit_system(
                                forge_core::audit_actions::SYSTEM_UPDATE_FAILED,
                                serde_json::json!({ "to": forge_server::update::status().latest.map(|r| r.version), "reason": e }),
                            )
                            .await;
                    }
                }
            };

            tracing::info!(restart = restart.is_some(), "shutting down");
            app.stop().await;

            if let Some(exe) = restart {
                forge_server::update::restart_into_self(&exe);
            }
        }
        Cmd::ResetMfa { login } => {
            use forge_core::ports::UserRepository;
            let state = Services::build(config).await?;
            let login = login.trim().to_lowercase();
            let user = if login.contains('@') {
                state.store.find_user_by_email(&login).await?
            } else {
                state.store.find_user_by_username(&login).await?
            }
            .ok_or_else(|| anyhow::anyhow!("no user `{login}`"))?;

            let removed = state.sign_in.passkeys.remove_all(user.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            state.store.set_totp_secret(user.id, None).await?;
            state.identity.revoke_all(user.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;

            // A reset is account-compromise recovery: API keys go too.
            let keys = forge_core::ports::ApiKeyRepository::delete_user_api_keys(&state.store, user.id).await?;
            state
                .audit_system(
                    forge_core::audit_actions::AUTH_MFA_RESET,
                    serde_json::json!({
                        "user": user.id,
                        "passkeys_removed": removed,
                        "api_keys_revoked": keys,
                        "via": "forge-server reset-mfa",
                    }),
                )
                .await;
            println!(
                "{login}: removed {removed} passkey(s) and the authenticator app, revoked {keys} API key(s); all sessions signed out. \
                 Sign in with the password and enroll MFA again."
            );
        }
        Cmd::ResetPassword { login, generate, password_stdin, revoke_api_keys } => {
            let password = if generate {
                forge_secrets::crypto::random_token::<18>()
            } else {
                debug_assert!(password_stdin, "clap requires one of the two");
                let mut line = String::new();
                std::io::stdin().lock().read_line(&mut line)?;
                line.trim_end_matches(['\r', '\n']).to_owned()
            };

            // Checked before the database is opened, like `init`.
            forge_identity::password::validate(&password).map_err(anyhow::Error::msg)?;
            let state = Services::build(config).await?;
            let r = bootstrap::local_reset_password(&state, &login, &password, revoke_api_keys).await?;
            let login = login.trim().to_lowercase();

            if generate {
                println!("{password}");
                eprintln!("{login}: new password set (printed above, shown only once); all sessions signed out.");
            } else {
                println!("{login}: new password set; all sessions signed out.");
            }

            if let Some(n) = r.api_keys_revoked {
                eprintln!("revoked {n} API key(s).");
            }

            if r.had_no_password {
                eprintln!("note: this account used only single sign-on; it can now also sign in with the password.");
            }

            if r.disabled {
                eprintln!("note: the account is disabled; an administrator must enable it before it can sign in.");
            }
        }
        Cmd::Init { username, email, name, generated_password } => {
            // A named PostgreSQL database is created on first use (never recreated).
            if forge_store::provision::create_if_missing(&config.database_url())
                .await
                .map_err(|e| anyhow::anyhow!("creating the database: {e}"))?
            {
                println!("created database {}", config.database_name());
            }

            let password = match std::env::var("FORGE_ADMIN_PASSWORD") {
                Ok(p) => p,
                Err(_) => {
                    let mut line = String::new();
                    std::io::stdin().lock().read_line(&mut line)?;
                    line.trim_end_matches(['\r', '\n']).to_owned()
                }
            };

            let username = match (&username, &email) {
                (None, None) => Some("admin".to_owned()),
                _ => username,
            };

            // Check everything before the database is created, so a rejected
            // password leaves no half-initialised installation behind.
            let (username, email) = forge_identity::sign_in_names(username.as_deref(), email.as_deref())?;
            forge_identity::password::validate(&password).map_err(anyhow::Error::msg)?;
            let state = Services::build(config).await?;
            let r = bootstrap::init_admin(
                &state,
                username.as_deref(),
                email.as_deref(),
                &name,
                &password,
                generated_password,
            )
            .await?;
            let login = username.or(email).unwrap_or_default();
            println!("created platform admin {login} ({}) and default org {}", r.user_id, r.workspace_id);
        }
        Cmd::Config => println!("{config:#?}"),
        Cmd::Mfa { action } => {
            let path = cli.config.as_deref().ok_or_else(|| {
                anyhow::anyhow!("pass --config /etc/forge/forge.toml (or set FORGE_CONFIG): the setting lives there")
            })?;
            let text = std::fs::read_to_string(path)?;
            let in_file = forge_identity::mfa_config::read(&text)?;
            let word = |v: bool| if v { "required" } else { "not required" };

            match action {
                MfaAction::Status => {
                    println!("MFA is {} ({}).", word(config.mfa_required()), path.display());

                    if in_file != config.mfa_required() {
                        println!("The file says {}; an environment variable overrides it.", word(in_file));
                    }
                }
                MfaAction::On | MfaAction::Off => {
                    let required = matches!(action, MfaAction::On);
                    if in_file == required {
                        println!("MFA is already {} in {}.", word(required), path.display());
                    } else {
                        let new = forge_identity::mfa_config::set(&text, required)?;
                        forge_identity::mfa_config::write_atomic(path, &new)?;
                        println!("MFA is now {} in {}.", word(required), path.display());
                    }

                    println!("Restart forge-server to apply it: systemctl restart forge-server");

                    if std::env::var("FORGE_REQUIRE_MFA").is_ok() || std::env::var("FORGE_DEV_SKIP_MFA").is_ok() {
                        println!("Note: FORGE_REQUIRE_MFA or FORGE_DEV_SKIP_MFA is set and overrides the file.");
                    }
                }
            }
        }
        Cmd::ElevatedTokens { action } => {
            let path = cli.config.as_deref().ok_or_else(|| {
                anyhow::anyhow!("pass --config /etc/forge/forge.toml (or set FORGE_CONFIG): the setting lives there")
            })?;
            let text = std::fs::read_to_string(path)?;
            let in_file = forge_identity::mfa_config::read_elevated(&text)?;
            let word = |v: bool| if v { "allowed" } else { "not allowed" };

            match action {
                MfaAction::Status => {
                    println!("Elevated tokens are {} ({}).", word(config.elevated_tokens_allowed()), path.display());

                    if in_file != config.elevated_tokens_allowed() {
                        println!("The file says {}; FORGE_ALLOW_ELEVATED_TOKENS overrides it.", word(in_file));
                    }
                }
                MfaAction::On | MfaAction::Off => {
                    let allowed = matches!(action, MfaAction::On);
                    if in_file == allowed {
                        println!("Elevated tokens are already {} in {}.", word(allowed), path.display());
                    } else {
                        let new = forge_identity::mfa_config::set_elevated(&text, allowed)?;
                        forge_identity::mfa_config::write_atomic(path, &new)?;
                        println!("Elevated tokens are now {} in {}.", word(allowed), path.display());
                    }

                    println!("Restart forge-server to apply it: systemctl restart forge-server");
                }
            }
        }
        Cmd::PublicAddress { action } => public_address(config, action).await?,
        Cmd::AllowedHosts { action } => allowed_hosts(config, action).await?,
        Cmd::SystemEmail { action } => system_email(config, action).await?,
        Cmd::AgentKey(cmd) => agent_key(config, cmd).await?,
        Cmd::Db(cmd) => db_command(&config, cmd).await?,
        Cmd::Analytics(AnalyticsCmd::Install { binary, sha256 }) => {
            let paths =
                forge_telemetry::analytics_install::paths(&config.data_dir, config.analytics.embedded_binary.clone());
            let target = paths.binary.clone();
            tokio::task::spawn_blocking(move || forge_telemetry::analytics_install::install(&paths, &binary, &sha256))
                .await??;
            println!("installed the analytics engine at {}", target.display());
            println!("set [analytics] engine = \"embedded\" and restart forge-server: systemctl restart forge-server");
        }
        Cmd::CheckMigrations => {
            let unknown = forge_store::Store::unknown_migrations(&config.database_url())
                .await
                .map_err(|e| anyhow::anyhow!("cannot read the database: {e}"))?;

            if !unknown.is_empty() {
                let list: Vec<String> = unknown.iter().map(i64::to_string).collect();
                eprintln!(
                    "the database has migrations this forge-server {} does not know: {}; it is older than the database",
                    forge_server::VERSION,
                    list.join(", ")
                );
                std::process::exit(3);
            }

            println!("every applied migration is known to forge-server {}", forge_server::VERSION);
        }
        Cmd::EnrollToken { cluster, hostname, ttl_minutes } => {
            let state = Services::build(config).await?;
            let token = bootstrap::local_enroll_token(&state, &cluster, &hostname, ttl_minutes).await?;
            println!("{token}");
        }
        Cmd::Release(ReleaseCmd::Keygen) => {
            let (private, public) = forge_server::update::keys::generate().map_err(anyhow::Error::msg)?;
            println!("private (FORGE_RELEASE_KEY, keep secret): {private}");
            println!("public  (update::RELEASE_PUBLIC_KEY):     {public}");
        }
        Cmd::Release(ReleaseCmd::Pubkey) => {
            let key = std::env::var("FORGE_RELEASE_KEY").map_err(|_| anyhow::anyhow!("set FORGE_RELEASE_KEY"))?;
            println!("{}", forge_server::update::keys::public(&key).map_err(anyhow::Error::msg)?);
        }
        Cmd::Release(ReleaseCmd::Sign { file }) => {
            let key = std::env::var("FORGE_RELEASE_KEY").map_err(|_| anyhow::anyhow!("set FORGE_RELEASE_KEY"))?;
            let data = std::fs::read(&file)?;
            println!("{}", forge_server::update::keys::sign(&key, &data).map_err(anyhow::Error::msg)?);
        }
    }

    Ok(())
}
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}
#[cfg(test)]
mod docs_coverage {
    use clap::CommandFactory;

    fn page() -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../../docs/src/content/docs/reference/cli/forge-server.md");
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} is missing: {e}", path.display()))
    }

    fn walk(cmd: &clap::Command, path: &str, doc: &str, missing: &mut Vec<String>) {
        for a in cmd.get_arguments() {
            let id = a.get_id().as_str();
            if matches!(id, "help" | "version") {
                continue;
            }

            let shown = match a.get_long() {
                Some(l) => format!("--{l}"),
                None => format!("<{}>", id.to_uppercase()),
            };

            let alt = format!("[{}]", id.to_uppercase());
            if !doc.contains(&shown) && !doc.contains(&alt) {
                missing.push(format!("{path}: {shown}"));
            }
        }

        for sub in cmd.get_subcommands().filter(|s| s.get_name() != "help") {
            let p = format!("{path} {}", sub.get_name());
            if !doc.contains(&format!("## {p}\n")) && !doc.contains(&format!("### {p}\n")) {
                missing.push(format!("heading `## {p}`"));
            }

            walk(sub, &p, doc, missing);
        }
    }

    #[test]
    fn every_command_and_flag_is_documented() {
        let doc = page();
        let mut missing = Vec::new();
        walk(&super::Cli::command(), "forge-server", &doc, &mut missing);
        assert!(missing.is_empty(), "undocumented in reference/cli/forge-server.md: {missing:?}");
    }
}
