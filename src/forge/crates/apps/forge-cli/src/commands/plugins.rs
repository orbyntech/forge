//! `forge plugins`: install, list and manage plugins.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use clap::Subcommand;
use forge_sdk::manifest::Manifest;
use forge_sdk::signing::PublisherKey;
use serde_json::{Value, json};

use crate::error::{CliError, Exit, Result};
use crate::{Global, connect, target};

use crate::support::*;

#[derive(Subcommand, Debug)]
pub enum PluginsCmd {
    /// Installed plugins.
    List,
    /// Generate a publisher signing key (offline; keep the file secret).
    Keygen { out: PathBuf },
    /// Sign a plugin package (offline); prints the base64url signature.
    Sign {
        #[arg(long)]
        key: PathBuf,
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        artifact: PathBuf,
    },
    /// Install a signed package, approving the given permissions.
    Install {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        artifact: PathBuf,
        #[arg(long)]
        signature: String,
        #[arg(long = "approve")]
        approve: Vec<String>,
        /// Replace an installed plugin with this newer version.
        #[arg(long)]
        upgrade: bool,
    },
    /// Turn a plugin on (also releases a quarantined plugin).
    Enable { id: String },
    /// Turn a plugin off; it stays installed.
    Disable { id: String },
    /// Keep a plugin on its version (refuse upgrades).
    Pin { id: String },
    /// Allow upgrades again.
    Unpin { id: String },
    /// Uninstall a plugin.
    Remove {
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn plugins(g: &Global, cmd: PluginsCmd) -> Result<()> {
    let offline = |e: String| CliError::new(Exit::General, e);

    match cmd {
        PluginsCmd::Keygen { out } => {
            if out.exists() {
                return Err(CliError::new(
                    Exit::Conflict,
                    format!("{} already exists; refusing to overwrite a key", out.display()),
                ));
            }

            let (key, pkcs8) = PublisherKey::generate().map_err(|e| offline(e.to_string()))?;
            forge_secrets::write_private(&out, &pkcs8).map_err(|e| offline(e.to_string()))?;
            show(g, &json!({ "public_key": key.public_key_b64(), "key_file": out }), None)
        }
        PluginsCmd::Sign { key, manifest, artifact } => {
            let key = PublisherKey::from_pkcs8(&std::fs::read(key)?).map_err(|e| offline(e.to_string()))?;
            let m = std::fs::read(&manifest)?;
            Manifest::parse(std::str::from_utf8(&m).map_err(|e| offline(e.to_string()))?)
                .map_err(|e| offline(e.to_string()))?;
            show(g, &Value::String(key.sign(&m, &std::fs::read(artifact)?)), None)
        }
        cmd => {
            let t = target(g)?;
            let mut api = connect(g, &t).await?;

            let v = match cmd {
                PluginsCmd::List => api.get("/api/v1/plugins").await?,
                PluginsCmd::Install { manifest, artifact, signature, approve, upgrade } => {
                    api.post(
                        if upgrade { "/api/v1/plugins/upgrade" } else { "/api/v1/plugins" },
                        &json!({
                            "manifest_toml": std::fs::read_to_string(manifest)?,
                            "artifact_base64": STANDARD.encode(std::fs::read(artifact)?),
                            "signature": signature,
                            "approved_permissions": approve,
                        }),
                    )
                    .await?
                }
                PluginsCmd::Enable { id } => {
                    api.post(&format!("/api/v1/plugins/{}/enable", enc(&id)), &json!({})).await?
                }
                PluginsCmd::Disable { id } => {
                    api.post(&format!("/api/v1/plugins/{}/disable", enc(&id)), &json!({})).await?
                }
                PluginsCmd::Pin { id } => api.post(&format!("/api/v1/plugins/{}/pin", enc(&id)), &json!({})).await?,
                PluginsCmd::Unpin { id } => {
                    api.post(&format!("/api/v1/plugins/{}/unpin", enc(&id)), &json!({})).await?
                }
                PluginsCmd::Remove { id, yes } => {
                    confirm_delete(
                        g,
                        &DeletePrompt { what: &format!("Uninstall plugin {id} on {}?", t.server), expected: &id, yes },
                    )?;
                    api.call(reqwest::Method::DELETE, &format!("/api/v1/plugins/{}", enc(&id)), None).await?
                }
                PluginsCmd::Keygen { .. } | PluginsCmd::Sign { .. } => Value::Null,
            };

            show(g, &v, None)
        }
    }
}
