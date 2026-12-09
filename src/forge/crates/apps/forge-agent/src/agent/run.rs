//! The agent loop and its jittered waits.

use std::time::Duration;

use tokio::sync::watch;

use super::{Agent, RECONNECT};

impl Agent {
    /// Runs until `shutdown` is set. Reconnects with exponential backoff and
    /// full jitter so a fleet does not stampede a restarted control plane.
    pub async fn run(mut self, mut shutdown: watch::Receiver<bool>) {
        let mut failures: u32 = 0;
        let mut confirmed = false;

        loop {
            if *shutdown.borrow() {
                break;
            }

            // A stop ends a heartbeat in flight too (a slow server or a long
            // command), so the Windows service and systemd stop promptly.
            // Work cut short this way is what a crash would cut short; job
            // steps are idempotent.
            let beat = tokio::select! {
                biased;
                _ = shutdown.changed() => break,
                r = self.heartbeat() => r,
            };

            let wait = match beat {
                Ok(next) => {
                    if failures > 0 {
                        tracing::info!("reconnected to control plane");
                        self.note_link_error(None).await;
                    }

                    // After a self-update: we reached the control plane, so
                    // tell the helper to keep this version (issue #4).
                    if !confirmed && self.paths_marker_exists() {
                        let r = crate::helper::call(
                            &crate::helper::HelperRequest::ConfirmUpdate {},
                            Duration::from_secs(10),
                        )
                        .await;

                        // Only the new helper confirms, and only for this
                        // agent's version: an old helper still running
                        // keeps its watchdog armed.
                        if r.ok
                            && r.data.as_ref().is_some_and(|d| d["confirmed"] == true && d["version"] == crate::VERSION)
                        {
                            tracing::info!(version = crate::VERSION, "self-update confirmed");
                            confirmed = true;
                        }
                    } else {
                        confirmed = true;
                    }

                    failures = 0;
                    next
                }
                Err(e) => {
                    let d = RECONNECT.delay(failures, unit_random());
                    failures = failures.saturating_add(1);
                    let text = format!("{e:#}");
                    if text.contains(crate::pins::MISMATCH_MARK) {
                        tracing::error!(error = %text, retry_in = ?d, "the control plane presented a key this node does not pin");
                        self.note_link_error(Some(&text)).await;
                    } else {
                        tracing::warn!(error = %e, retry_in = ?d, "heartbeat failed");
                    }

                    // Pins added by hand (`forge-agent pins add`) apply at the
                    // next attempt, without re-enrolling.
                    self.reload_pins().await;
                    d
                }
            };

            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => {}
            }
        }

        tracing::info!("agent stopped");
    }
}

/// ±10 % jitter around `d`.
pub(super) fn jitter(d: Duration) -> Duration {
    d.mul_f64(0.9 + 0.2 * unit_random())
}

pub(crate) fn unit_random() -> f64 {
    let b = forge_secrets::crypto::random_bytes::<8>();
    #[allow(clippy::cast_precision_loss, reason = "53 random bits fit an f64 mantissa exactly")]
    let v = (u64::from_le_bytes(b) >> 11) as f64 / (1u64 << 53) as f64;
    v
}
