//! Applying signed key announcements and adopting an enrollment's pins as root.

#[cfg(unix)]
use forge_agent::error::AgentError;
#[cfg(unix)]
use forge_agent::helper::HelperResponse;
#[cfg(unix)]
use forge_agent::helper_trust;
#[cfg(unix)]
use forge_core::{Clock, SystemClock};

#[cfg(unix)]
use super::data;

/// Applies a control-plane key announcement (D-167) to the root-owned pin
/// file, once Forge's signature checks out against the helper's own pin.
/// A helper without a pin (a node set up before D-068) refuses: the agent
/// then keeps checking the CA and host name.
#[cfg(unix)]
pub(super) async fn server_pins(pin: Option<helper_trust::Pin>, keys: String) -> HelperResponse {
    let Some(pin) = pin else {
        return HelperResponse::failed("refused: this helper has no pin of Forge's command key to check the keys with");
    };

    let run = move || -> Result<serde_json::Value, String> {
        let raw = forge_secrets::crypto::b64url_decode(&keys).ok_or("refused: the keys are not base64url")?;
        let signed = <forge_proto::messages::SignedServerKeys as prost::Message>::decode(raw.as_slice())
            .map_err(|_| "refused: malformed keys".to_owned())?;
        let public = forge_secrets::crypto::b64url_decode(&pin.command_public_key).ok_or("bad pinned command key")?;
        let path = std::path::Path::new(forge_agent::pins::SYSTEM_DIR).join(forge_agent::pins::FILE);
        let changed = forge_agent::pins::apply_signed(&path, &signed, &public, &pin.server_id, SystemClock.now())
            .map_err(AgentError::from)?;

        if changed {
            tracing::info!(path = %path.display(), "control-plane key pins updated from Forge's announcement");
        }

        Ok(serde_json::json!({ "changed": changed }))
    };

    match tokio::task::spawn_blocking(run).await {
        Ok(r) => data(r),
        Err(e) => HelperResponse::failed(e.to_string()),
    }
}

/// `pin`: adopts the control-plane key pins the enrollment staged as the
/// agent user (D-167), only when no root-owned pin file exists yet.
pub(crate) fn adopt_enrollment_pins(agent_dir: &std::path::Path) {
    use forge_agent::pins;

    if !pins::root_owned(agent_dir) {
        return;
    }

    let system = std::path::Path::new(pins::SYSTEM_DIR).join(pins::FILE);
    match pins::adopt_staged(&pins::staged_path(agent_dir), &system) {
        Ok(pins::Adoption::Adopted(n)) => println!("pinned {n} control-plane key(s) in {}", system.display()),
        Ok(pins::Adoption::KeptExisting) => println!("kept the existing pin file {}", system.display()),
        Ok(pins::Adoption::NothingStaged) => {}
        Err(e) => {
            eprintln!("forge-agent-helper pin: {e}");
            std::process::exit(1);
        }
    }
}
