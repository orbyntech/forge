//! `forge-server mfa status|on|off` (D-064, D-285): the break-glass path
//! for the MFA policy. `on` and `off` edit `[security] require_mfa` in
//! `forge.toml` and ask the next start to clear the setting a platform
//! administrator made in the console, so the file decides again.
//!
//! The command runs as root (it edits `/etc/forge/forge.toml`), so it never
//! writes the server's database: the server clears the setting itself when
//! it starts. `status` only reads the database, read-only.

use std::path::Path;

use forge_identity::mfa_config;
use forge_identity::mfa_policy::{SETTING_KEY, parse_setting};
use forge_server::ServerConfig;

use super::args::MfaAction;

fn word(v: bool) -> &'static str {
    if v { "required" } else { "not required" }
}

/// Whether `FORGE_REQUIRE_MFA` or `FORGE_DEV_SKIP_MFA` is set.
fn env_set() -> bool {
    std::env::var("FORGE_REQUIRE_MFA").is_ok() || std::env::var("FORGE_DEV_SKIP_MFA").is_ok()
}

/// `forge-server mfa status|on|off`.
pub(crate) async fn mfa(config: ServerConfig, path: Option<&Path>, action: MfaAction) -> anyhow::Result<()> {
    let path = path.ok_or_else(|| {
        anyhow::anyhow!("pass --config /etc/forge/forge.toml (or set FORGE_CONFIG): the setting lives there")
    })?;
    let text = tokio::fs::read_to_string(path).await?;

    match action {
        MfaAction::Status => status(&config, path, &text).await,
        MfaAction::On | MfaAction::Off => switch(&config, path, &text, matches!(action, MfaAction::On)).await,
    }
}

async fn status(config: &ServerConfig, path: &Path, text: &str) -> anyhow::Result<()> {
    let configured = config.configured_mfa_required();
    println!("forge.toml ({}): {}", path.display(), word(mfa_config::read(text)?));

    if env_set() {
        println!("Environment: FORGE_REQUIRE_MFA or FORGE_DEV_SKIP_MFA is set, which makes it {}", word(configured));
    }

    let dir = config.data_dir.clone();
    let pending = tokio::task::spawn_blocking(move || mfa_config::clear_requested(&dir)).await?;

    // The console setting lives in the database; read it without writing.
    let setting = match forge_store::Store::peek_setting(&config.database_url(), SETTING_KEY).await {
        Ok(v) => {
            let v = v.as_deref().and_then(parse_setting);
            println!("Console setting: {}", v.map_or("not set", word));
            v
        }
        Err(e) => {
            println!("Console setting: unknown, the database could not be read ({e})");
            None
        }
    };

    if pending && setting.is_some() {
        println!("The console setting is cleared at the next start of forge-server (forge-server mfa on|off).");
    }

    match setting.filter(|_| !pending) {
        Some(v) => println!("Effective: MFA is {} for protected actions (from the console setting).", word(v)),
        None => println!(
            "Effective: MFA is {} for protected actions (from forge.toml and the environment).",
            word(configured)
        ),
    }

    Ok(())
}

async fn switch(config: &ServerConfig, path: &Path, text: &str, required: bool) -> anyhow::Result<()> {
    if mfa_config::read(text)? == required {
        println!("MFA is already {} in {}.", word(required), path.display());
    } else {
        let new = mfa_config::set(text, required)?;
        let file = path.to_path_buf();
        tokio::task::spawn_blocking(move || mfa_config::write_atomic(&file, &new)).await??;
        println!("MFA is now {} in {}.", word(required), path.display());
    }

    // Break glass: the file decides again, whatever was set in the console.
    let dir = config.data_dir.clone();

    match tokio::task::spawn_blocking(move || mfa_config::request_clear(&dir)).await? {
        Ok(()) => println!("Any MFA setting made in the console is cleared when forge-server starts."),
        Err(e) => println!(
            "Could not ask forge-server to clear the console setting ({e}); a setting made in Settings → Sign-in still applies."
        ),
    }

    println!("Restart forge-server to apply it: systemctl restart forge-server");

    if env_set() {
        println!("Note: FORGE_REQUIRE_MFA or FORGE_DEV_SKIP_MFA is set and overrides the file.");
    }

    Ok(())
}
