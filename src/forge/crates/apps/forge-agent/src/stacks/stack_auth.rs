//! Registry credentials for one `docker compose` command (D-158 for
//! stacks). The server sends the credentials of the Forge registries that
//! serve the stack's images in the signed command; the helper writes them
//! to a private, temporary Docker config folder, points `DOCKER_CONFIG` at
//! it for that one command and removes it afterwards. Root's own
//! `~/.docker/config.json` is never read or changed.
//!
//! The folder is 0700 and `config.json` 0600, both root's. Credentials never
//! appear in argv, logs or errors.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use forge_catalog::swarm::RegistryAuth;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::error::{AgentError, AgentResult};

/// Where the temporary config folders live (root-only, tmpfs on most systems).
const AUTH_BASE: &str = "/run/forge-stack-auth";
/// Root's Compose plugin folder, linked into the temporary config so a
/// plugin installed per user is still found.
const ROOT_PLUGINS: &str = "/root/.docker/cli-plugins";
/// Age after which a leftover config folder (a helper that crashed mid
/// command) is removed; far longer than any Compose command runs.
const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(6 * 3600);
/// The key Docker uses for Docker Hub in `config.json`.
const DOCKER_HUB_KEY: &str = "https://index.docker.io/v1/";

/// The decoded `X-Registry-Auth` body.
#[derive(Deserialize)]
struct AuthBody {
    username: String,
    password: String,
    serveraddress: String,
}

/// `config.json` with an `auths` entry for each credential.
pub fn config_json(auths: &[RegistryAuth]) -> AgentResult<String> {
    let mut entries = Map::new();

    for a in auths {
        let raw = forge_secrets::crypto::b64url_decode(a.0.trim_end_matches('='))
            .ok_or_else(|| AgentError::invalid("invalid registry credentials"))?;
        let body: AuthBody =
            serde_json::from_slice(&raw).map_err(|_| AgentError::invalid("invalid registry credentials"))?;
        let pair = format!("{}:{}", body.username, body.password);
        let auth = base64::engine::general_purpose::STANDARD.encode(pair.as_bytes());

        let key = match body.serveraddress.as_str() {
            "docker.io" | "index.docker.io" | "registry-1.docker.io" => DOCKER_HUB_KEY.to_owned(),
            host => host.to_owned(),
        };

        entries.insert(key, json!({ "auth": auth }));
    }

    Ok(Value::Object(Map::from_iter([("auths".to_owned(), Value::Object(entries))])).to_string())
}

/// A temporary Docker config folder, removed on drop.
#[derive(Debug)]
pub struct DockerConfig {
    dir: PathBuf,
}

impl DockerConfig {
    /// Writes the credentials below `/run`; `None` when there are none.
    pub fn create(auths: &[RegistryAuth]) -> AgentResult<Option<Self>> {
        Self::create_in(Path::new(AUTH_BASE), auths)
    }

    pub(crate) fn create_in(base: &Path, auths: &[RegistryAuth]) -> AgentResult<Option<Self>> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

        if auths.is_empty() {
            return Ok(None);
        }

        let json = config_json(auths)?;
        let err = |e: std::io::Error| AgentError::io("registry credentials", e);
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(base).map_err(err)?;
        std::fs::set_permissions(base, std::fs::Permissions::from_mode(0o700)).map_err(err)?;
        sweep_stale(base, STALE_AFTER);

        // A fresh, unguessable folder: `create` fails rather than reuse one.
        let dir = base.join(forge_secrets::crypto::random_token::<12>());
        std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(err)?;
        let cfg = Self { dir };

        let file = cfg.dir.join("config.json");
        crate::private_file::write_private(&file, &json)?;

        if Path::new(ROOT_PLUGINS).is_dir() {
            std::os::unix::fs::symlink(ROOT_PLUGINS, cfg.dir.join("cli-plugins")).map_err(err)?;
        }

        Ok(Some(cfg))
    }

    /// The folder for `DOCKER_CONFIG`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for DockerConfig {
    fn drop(&mut self) {
        // Best effort: a leftover folder is root-only and replaced next time.
        if let Err(e) = std::fs::remove_dir_all(&self.dir) {
            tracing::warn!(error = %e, "could not remove a temporary registry credential folder");
        }
    }
}

/// Removes config folders below `base` older than `max_age`: a helper that
/// crashed or was killed mid command never dropped its [`DockerConfig`].
/// Best effort: a folder that cannot be read or removed is logged and left.
pub(crate) fn sweep_stale(base: &Path, max_age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(base) else { return };

    for entry in entries.flatten() {
        let path = entry.path();

        // A time in the future (clock set back) counts as new: kept.
        let age = entry.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().unwrap_or_default());

        if !matches!(age, Ok(a) if a > max_age) {
            continue;
        }

        if let Err(e) = std::fs::remove_dir_all(&path) {
            tracing::warn!(error = %e, "could not remove a stale registry credential folder");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn auth(user: &str, pass: &str, host: &str) -> RegistryAuth {
        let body = json!({ "username": user, "password": pass, "serveraddress": host }).to_string();
        let mut s = forge_secrets::crypto::b64url(body.as_bytes());

        while !s.len().is_multiple_of(4) {
            s.push('=');
        }

        RegistryAuth(s)
    }

    #[test]
    fn config_has_one_entry_per_registry() {
        let text = config_json(&[auth("bot", "s3cret", "ghcr.io"), auth("me", "pw", "docker.io")]).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let ghcr = v["auths"]["ghcr.io"]["auth"].as_str().unwrap();
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(ghcr).unwrap(), b"bot:s3cret");
        assert!(v["auths"][DOCKER_HUB_KEY]["auth"].is_string());
        assert!(config_json(&[RegistryAuth("bm90IGpzb24".into())]).is_err());
    }

    /// Bad credentials are invalid input, and the text never carries them.
    #[test]
    fn credential_refusals_are_pinned() {
        for bad in ["bm90IGpzb24", "not base64 at all!"] {
            let e = config_json(&[RegistryAuth(bad.into())]).unwrap_err();
            assert_eq!(crate::error::seen(e), ("Invalid", "invalid registry credentials".to_owned()));
        }
    }

    #[test]
    fn folder_is_private_and_removed() {
        let base = tempfile::tempdir().unwrap();
        assert!(DockerConfig::create_in(base.path(), &[]).unwrap().is_none());

        let cfg = DockerConfig::create_in(base.path(), &[auth("bot", "t", "ghcr.io")]).unwrap().unwrap();
        let dir = cfg.path().to_path_buf();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(dir.join("config.json")).unwrap().permissions().mode() & 0o777, 0o600);

        drop(cfg);
        assert!(!dir.exists());
    }

    #[test]
    fn stale_folders_are_swept() {
        let base = tempfile::tempdir().unwrap();
        let left = base.path().join("leftover");
        std::fs::create_dir(&left).unwrap();
        std::fs::write(left.join("config.json"), "{}").unwrap();

        sweep_stale(base.path(), std::time::Duration::from_secs(3600));
        assert!(left.exists(), "a recent folder may belong to a running command");

        sweep_stale(base.path(), std::time::Duration::ZERO);
        assert!(!left.exists());
    }
}
