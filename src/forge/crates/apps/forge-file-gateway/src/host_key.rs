//! The gateway's Ed25519 SSH host key: loading, creation and fingerprint.

use std::path::Path;

use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
use russh::keys::ssh_key::{HashAlg, LineEnding, PrivateKey};

/// The gateway's SSH host key. Clients verify its fingerprint.
pub struct HostKey {
    pub(crate) key: PrivateKey,
}

impl std::fmt::Debug for HostKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostKey").field("fingerprint", &self.fingerprint()).finish()
    }
}

impl HostKey {
    /// Loads the Ed25519 host key at `path`, creating it (mode 0600) on first
    /// use. Delete the file and restart to rotate it.
    pub fn load_or_create(path: &Path) -> Result<Self, String> {
        load_or_create_host_key(path).map(|key| Self { key })
    }

    /// `SHA256:…` fingerprint for clients to verify.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.key)
    }
}

fn load_or_create_host_key(path: &Path) -> Result<PrivateKey, String> {
    if let Ok(pem) = std::fs::read_to_string(path) {
        return PrivateKey::from_openssh(pem.as_bytes()).map_err(|e| format!("invalid SFTP host key: {e}"));
    }

    let pair = Ed25519Keypair::from_seed(&forge_secrets::crypto::random_bytes::<32>());
    let key = PrivateKey::new(KeypairData::Ed25519(pair), "orbyn-forge-sftp").map_err(|e| e.to_string())?;
    let pem = key.to_openssh(LineEnding::LF).map_err(|e| e.to_string())?;

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }

    write_private(path, pem.as_bytes())?;

    Ok(key)
}

fn write_private(path: &Path, data: &[u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        f.write_all(data).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, data).map_err(|e| e.to_string())
    }
}

fn fingerprint(key: &PrivateKey) -> String {
    key.public_key().fingerprint(HashAlg::Sha256).to_string()
}
