//! What to log when the pin file is unusable or a server's key is not pinned.

use std::path::Path;

use super::PinError;

/// What to log when the pin file exists but cannot be used: the agent
/// then refuses to connect rather than fall back to the CA and host name.
#[must_use]
pub fn unreadable_message(e: &PinError, path: &Path) -> String {
    format!(
        "the pin file {} cannot be used ({e}); refusing to connect to the control plane. Run 'forge-agent pins reset' then 'forge-agent pins fetch', or remove {}",
        path.display(),
        path.display()
    )
}

/// Part of every [`mismatch_message`], to recognise it in an error chain.
pub const MISMATCH_MARK: &str = "is not pinned (pinned:";

/// The message for a server whose key is not pinned.
#[must_use]
pub fn mismatch_message(presented: &str, pinned: &[String], endpoint: &str) -> String {
    let pinned: Vec<String> = pinned.iter().map(|p| forge_pki::short_fingerprint(p)).collect();
    format!(
        "server key {} is not pinned (pinned: {}). If the server's key changed, run 'forge-server agent-key show' on the server and 'forge-agent pins add <fingerprint>' on this node. If it did not, something else is answering on {endpoint}.",
        forge_pki::short_fingerprint(presented),
        if pinned.is_empty() { "none".to_owned() } else { pinned.join(", ") },
    )
}
