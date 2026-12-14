//! The listener certificate of the running analytics worker and its
//! renewal (D-145): a new one is handed over at two thirds of the current
//! one's life, or at once when the key changes (D-167).

use std::sync::{Mutex, PoisonError};

use forge_analytics_proto::config::AgentTls;
use forge_core::Timestamp;

use super::supervisor::{ListenerCert, ListenerCerts};

/// The validity of the listener certificate the running worker serves, and
/// its renewal (D-145).
#[derive(Debug, Default)]
pub(super) struct ListenerCertState(Mutex<Option<(Timestamp, Timestamp, u64)>>, Mutex<Option<Timestamp>>);

/// What one renewal check did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Renewal {
    NotDue,
    Renewed,
    /// Issuing or sending failed; tried again at the next check.
    Failed(String),
}

/// Most one renewal failure warning per this long; the rest are debug lines.
const RENEW_WARN_EVERY: i64 = 3_600_000;
/// With less than this left and no renewal, the worker is restarted, which
/// hands it a fresh certificate.
const RENEW_LAST_CHANCE: i64 = 24 * 3_600_000;

impl ListenerCertState {
    /// The worker (re)started with `cert`.
    pub(super) fn started(&self, cert: Option<&ListenerCert>, generation: u64) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = cert.map(|c| (c.not_before, c.not_after, generation));
    }

    /// Due at two thirds of its life, like agent certificates, or at once
    /// when the key changed (D-167).
    pub(super) fn due(&self, now: Timestamp, generation: u64) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|(nb, na, g)| g != generation || forge_pki::renewal_due(nb, na, now))
    }

    /// Less than [`RENEW_LAST_CHANCE`] left: restart the worker instead.
    pub(super) fn expiring(&self, now: Timestamp) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|(_, na, _)| now.0 >= na.0 - RENEW_LAST_CHANCE)
    }

    /// When due, issues a new certificate and hands it to `send`; records it
    /// once sent. A failure is tried again at the next check (the current
    /// certificate still has a third of its life) and warned about at most
    /// once an hour.
    pub(super) async fn renew<F, Fut, E>(&self, certs: &dyn ListenerCerts, now: Timestamp, send: F) -> Renewal
    where
        F: FnOnce(AgentTls) -> Fut,
        Fut: std::future::Future<Output = Result<(), E>>,
        E: std::fmt::Display,
    {
        let generation = certs.generation();
        if !self.due(now, generation) {
            return Renewal::NotDue;
        }

        let result = match certs.issue(now) {
            Ok(cert) => {
                let validity = (cert.not_before, cert.not_after, generation);
                send(cert.tls).await.map(|()| validity).map_err(|e| format!("sending it to the worker: {e}"))
            }
            Err(e) => Err(format!("issuing it: {e}")),
        };

        match result {
            Ok(validity) => {
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(validity);
                *self.1.lock().unwrap_or_else(PoisonError::into_inner) = None;
                tracing::info!(not_after = validity.1.0, "analytics worker listener certificate renewed");
                Renewal::Renewed
            }
            Err(e) => {
                let mut warned = self.1.lock().unwrap_or_else(PoisonError::into_inner);
                if warned.is_none_or(|w| now.0 - w.0 >= RENEW_WARN_EVERY) {
                    *warned = Some(now);
                    tracing::warn!(error = %e, "renewing the analytics worker's listener certificate failed; retrying");
                } else {
                    tracing::debug!(error = %e, "renewing the analytics worker's listener certificate failed");
                }

                Renewal::Failed(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 3600 * 1000;

    /// Issues 90-day certificates and counts them.
    #[derive(Debug, Default)]
    struct Fake(Mutex<u32>);

    impl ListenerCerts for Fake {
        fn issue(&self, now: Timestamp) -> Result<ListenerCert, forge_pki::PkiError> {
            let mut n = self.0.lock().unwrap();
            *n += 1;

            Ok(ListenerCert {
                tls: AgentTls { cert_pem: format!("cert {n}"), key_pem: "key".into() },
                not_before: now,
                not_after: Timestamp(now.0 + 90 * DAY),
            })
        }
    }

    /// A long-running worker gets a new certificate at two thirds of the
    /// current one's life, again for each new one, and a failed hand-over
    /// is tried again at the next check: never an expired certificate.
    #[tokio::test]
    async fn the_listener_certificate_is_renewed_before_it_expires() {
        let (certs, state) = (Fake::default(), ListenerCertState::default());
        let start = Timestamp(1_800_000_000_000);
        state.started(Some(&certs.issue(start).unwrap()), 0);
        let sent: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let ok = |tls: AgentTls| {
            sent.lock().unwrap().push(tls.cert_pem);
            async { Ok::<(), String>(()) }
        };
        assert_eq!(state.renew(&certs, Timestamp(start.0 + 59 * DAY), ok).await, Renewal::NotDue);
        let due = Timestamp(start.0 + 60 * DAY);
        let failed = state.renew(&certs, due, |_| async { Err::<(), _>("worker busy") }).await;
        assert!(matches!(failed, Renewal::Failed(e) if e.contains("worker busy")));
        assert!(state.due(due, 0) && !state.expiring(due), "still due after a failed hand-over");
        assert!(state.expiring(Timestamp(start.0 + 89 * DAY)), "a day before expiry: restart for a new one");
        assert_eq!(state.renew(&certs, due, ok).await, Renewal::Renewed);
        assert_eq!(sent.lock().unwrap().as_slice(), ["cert 3"]);
        assert!(!state.due(Timestamp(due.0 + 59 * DAY), 0) && state.due(Timestamp(due.0 + 60 * DAY), 0));

        // Each renewal is checked well before its expiry, so the worker never
        // serves an expired one however long it runs.
        let mut now = due;

        for _ in 0..10 {
            now = Timestamp(now.0 + 60 * DAY);
            assert_eq!(state.renew(&certs, now, ok).await, Renewal::Renewed);
        }

        assert_eq!(sent.lock().unwrap().len(), 11);

        // A restart starts over with the certificate handed over at start.
        state.started(None, 0);
        assert!(!state.due(Timestamp(now.0 + 1_000 * DAY), 0), "no listener: nothing to renew");
    }

    /// D-167: after the control-plane key switches, the worker gets a
    /// certificate for the new key at the next check, however young the
    /// current one is.
    #[tokio::test]
    async fn a_new_key_is_handed_to_the_worker_at_once() {
        #[derive(Debug, Default)]
        struct Switching(Fake, std::sync::atomic::AtomicU64);
        impl ListenerCerts for Switching {
            fn issue(&self, now: Timestamp) -> Result<ListenerCert, forge_pki::PkiError> {
                self.0.issue(now)
            }
            fn generation(&self) -> u64 {
                self.1.load(std::sync::atomic::Ordering::SeqCst)
            }
        }
        let (certs, state) = (Switching::default(), ListenerCertState::default());
        let start = Timestamp(1_800_000_000_000);
        state.started(Some(&certs.issue(start).unwrap()), certs.generation());
        let ok = |_: AgentTls| async { Ok::<(), String>(()) };
        assert_eq!(state.renew(&certs, Timestamp(start.0 + DAY), ok).await, Renewal::NotDue);
        certs.1.store(1, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(state.renew(&certs, Timestamp(start.0 + DAY), ok).await, Renewal::Renewed);
        assert_eq!(state.renew(&certs, Timestamp(start.0 + 2 * DAY), ok).await, Renewal::NotDue);
    }
}
