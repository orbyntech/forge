//! Control-plane key pins, the link's TLS and certificate renewal.

use std::time::Duration;

use forge_core::Clock;
use forge_proto::messages::{RenewRequest, RenewResponse};
use forge_proto::paths;
use prost::Message;

use crate::error::AgentError;
use crate::tls;

use super::Agent;

impl Agent {
    /// Pins the control-plane keys Forge announced (D-167). The reply came
    /// over this agent's verified link (pinned key, or the CA and host name
    /// for an agent enrolled before). Where root owns the pin file the root
    /// helper writes it after checking Forge's signature itself; otherwise
    /// the agent checks it and writes its own file.
    pub(super) async fn apply_server_keys(&mut self, signed: &forge_proto::messages::SignedServerKeys) {
        let now = self.clock.now();

        let Some(public) = forge_secrets::crypto::b64url_decode(&self.identity.command_public_key) else {
            return;
        };

        let keys = match forge_proto::verify_server_keys(&public, signed, &self.identity.server_id, now) {
            Ok(k) => k,
            Err(e) => {
                tracing::warn!(error = %e, "ignoring a control-plane key announcement");
                return;
            }
        };

        // Only when something would change: most heartbeats change nothing.
        match self.pins.clone().apply_verified(&keys, now.0) {
            Ok(false) => return,
            Err(e @ (crate::pins::PinError::Stale { .. } | crate::pins::PinError::Replayed(_))) => {
                tracing::warn!(error = %e, "ignoring a control-plane key announcement");
                return;
            }
            // Let the writer report anything else (a full set, say).
            Ok(true) | Err(_) => {}
        }

        let path = self.paths.pins();

        let result = if crate::pins::root_owned(&self.paths.dir) {
            let encoded = forge_secrets::crypto::b64url(&prost::Message::encode_to_vec(signed));
            let r = crate::helper::call(
                &crate::helper::HelperRequest::ServerPins { keys: encoded },
                Duration::from_secs(10),
            )
            .await;
            if r.ok { Ok(()) } else { Err(AgentError::failed(r.error.unwrap_or_else(|| "the helper refused".into()))) }
        } else {
            let (signed, server_id) = (signed.clone(), self.identity.server_id.clone());
            tokio::task::spawn_blocking(move || crate::pins::apply_signed(&path, &signed, &public, &server_id, now))
                .await
                .map_err(AgentError::from)
                .and_then(|r| r.map(|_| ()).map_err(AgentError::from))
        };

        match result {
            Ok(()) => self.reload_pins().await,
            Err(e) => {
                tracing::warn!(error = %e, "could not pin the control-plane keys; will retry");

                // The pin file may be what failed: re-read it (fails closed).
                self.reload_pins().await;
            }
        }
    }

    /// Re-reads the pin file; when it changed, reconnects with the new set.
    pub(super) async fn reload_pins(&mut self) {
        let path = self.paths.pins();
        let loaded = tokio::task::spawn_blocking(move || crate::pins::load(&path)).await;
        let set = match loaded {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                // Fail closed: never fall back to the CA and host name.
                let m = crate::pins::unreadable_message(&e, &self.paths.pins());
                tracing::error!(error = %e, "{m}");

                if !self.pins_broken {
                    match self.rebuild_tls(&[], true).await {
                        Ok(()) => self.pins_broken = true,
                        Err(e) => tracing::warn!(error = %e, "could not close the link after a pin-file error"),
                    }
                }

                self.note_link_error(Some(&m)).await;

                return;
            }
            Err(e) => {
                tracing::warn!(error = %e, "reading the pinned control-plane keys failed");
                return;
            }
        };

        if !self.pins_broken && set.fingerprints() == self.pins.fingerprints() {
            self.pins = set;
            return;
        }

        if let Err(e) = self.rebuild_tls(&set.fingerprints(), false).await {
            tracing::warn!(error = %e, "could not apply the pinned control-plane keys");
            return;
        }

        let shown: Vec<String> = set.fingerprints().iter().map(|f| forge_pki::short_fingerprint(f)).collect();
        tracing::info!(pins = %shown.join(", "), "control-plane key pins updated");
        self.pins = set;
        self.pins_broken = false;
    }

    /// New TLS settings for the link and the spool upload: by `pins` (CA
    /// and host name when empty), or with `closed` accepting no server.
    async fn rebuild_tls(&mut self, pins: &[String], closed: bool) -> anyhow::Result<()> {
        let (ca, cert, key) = (self.paths.ca(), self.paths.cert(), self.paths.key());
        let (ca, cert, key) = tokio::task::spawn_blocking(move || -> std::io::Result<(String, String, String)> {
            Ok((std::fs::read_to_string(ca)?, std::fs::read_to_string(cert)?, std::fs::read_to_string(key)?))
        })
        .await??;
        let endpoint = self.link.endpoint().authority();

        let tls = if closed {
            // No key is pinned, so the verifier refuses every server.
            tls::mutual_pinned(&[], &endpoint, &cert, &key)?
        } else {
            tls::for_agent(pins, &endpoint, &ca, &cert, &key)?
        };

        if let Some(a) = &self.analytics {
            a.set_tls(tls.clone());
        }

        self.link.set_tls(tls);

        Ok(())
    }

    /// Records (or with `None` clears) a link failure for `forge-agent status`.
    pub(super) async fn note_link_error(&self, error: Option<&str>) {
        let path = self.paths.link_error();

        let r = match error {
            Some(e) => tokio::fs::write(&path, e).await,
            None => match tokio::fs::remove_file(&path).await {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            },
        };

        if let Err(e) = r {
            tracing::debug!(error = %e, "could not record the link status");
        }
    }

    /// Rotates the client certificate with a new key.
    pub(super) async fn renew(&mut self) -> anyhow::Result<()> {
        let hostname = sysinfo::System::host_name().unwrap_or_else(|| "agent".into());
        let csr = forge_pki::AgentCsr::generate(&hostname)?;
        let body = self
            .link
            .request(http::Method::POST, paths::RENEW, RenewRequest { csr_pem: csr.csr_pem }.encode_to_vec())
            .await?;
        let resp = RenewResponse::decode(body.as_slice())?;
        self.paths.save_credentials(&csr.key_pem, &resp.cert_pem)?;
        let ca = std::fs::read_to_string(self.paths.ca())?;
        let tls = tls::for_agent(
            &self.pins.fingerprints(),
            &self.link.endpoint().authority(),
            &ca,
            &resp.cert_pem,
            &csr.key_pem,
        )?;

        if let Some(a) = &self.analytics {
            a.set_tls(tls.clone());
        }

        self.link.set_tls(tls);
        tracing::info!("agent certificate renewed");

        Ok(())
    }
}
