//! The runner that checks every described app and reports changes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use forge_catalog::health::{Check, Purpose};
use forge_proto::messages::{HealthReport, MAX_HEALTH_REPORTS};

use super::*;

/// Per (environment, app): the workload generation and when it was first seen.
pub(crate) type Generations = HashMap<(String, String), (String, Instant)>;

/// The checks of every app described on this node.
#[derive(Debug, Clone, Default)]
pub struct Runner {
    pub(crate) tracked: Arc<Mutex<TrackedMap>>,
    /// The workload generation of each app (from the default check's
    /// lookup) and when this agent first saw it.
    pub(crate) generations: Arc<Mutex<Generations>>,
    /// The background loop was started (once).
    pub(crate) started: Arc<std::sync::atomic::AtomicBool>,
    /// Vault-backed header values, held in memory only (D-111).
    pub(crate) secrets: crate::health::secrets::Secrets,
}

impl Runner {
    /// Where Forge is, for asking it for vault-backed header values.
    pub fn set_control(&self, endpoint: &crate::link::Endpoint, tls: Arc<rustls::ClientConfig>) {
        self.secrets.set_control(endpoint, tls);
    }

    /// Starts the background loop once, from inside the agent's async
    /// runtime (the first heartbeat). A no-op before [`init`], after the
    /// first call, and outside a Tokio runtime, so it can never panic at
    /// startup (the lab found `Agent::load` running before the runtime).
    pub fn ensure_started(&self) {
        use std::sync::atomic::Ordering;
        let Some(dir) = DIR.get().cloned() else { return };
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };

        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }

        let r = self.clone();
        handle.spawn(async move { r.run(dir).await });
    }
    pub(crate) async fn run(self, dir: PathBuf) {
        let sem = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT));

        // A random phase spreads nodes over the period.
        tokio::time::sleep(Duration::from_millis(u64::from(rand_u16()) % 10_000)).await;
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut apps: Vec<Descriptor> = Vec::new();
        let mut loaded: Option<Instant> = None;
        let mut default_due: Option<Instant> = None;
        let mut due: HashMap<Key, Instant> = HashMap::new();

        loop {
            tick.tick().await;
            let now = Instant::now();

            // Vault values whose time is up leave memory, asked for again or not.
            self.secrets.purge(now);
            let changed = CHANGED.swap(false, std::sync::atomic::Ordering::SeqCst);
            if changed || loaded.is_none_or(|t| now.duration_since(t) >= PERIOD) {
                apps = load_all(&dir);
                loaded = Some(now);
                self.forget_missing(&apps);
                due.retain(|k, _| apps.iter().any(|a| a.environment == k.0 && a.name == k.1));
            }

            // The default check, which also finds the workload generation.
            if default_due.is_none_or(|t| now >= t) {
                default_due = Some(now + PERIOD);
                let ambiguous = ambiguous_ports(&apps);

                for d in apps.iter() {
                    let Ok(permit) = sem.clone().try_acquire_owned() else {
                        tracing::debug!("health checks throttled this period");
                        break;
                    };

                    let amb = d.listen_port.is_some_and(|p| ambiguous.contains(&p));
                    let (r, d) = (self.clone(), d.clone());
                    tokio::spawn(async move {
                        let a = check(&d, amb).await;
                        drop(permit);
                        r.note_generation(&d, &a.generation);

                        if d.default_checks {
                            r.record(&d, a);
                        }
                    });
                }
            }

            // Configured checks, each at its own period.
            for d in apps.iter() {
                for (purpose, c) in self.plan(d, now, &mut due) {
                    let Ok(permit) = sem.clone().try_acquire_owned() else {
                        // Try again at the next tick.
                        due.remove(&key_of(d, purpose, &c.name));
                        continue;
                    };

                    let (r, d) = (self.clone(), d.clone());
                    tokio::spawn(async move {
                        let outcome = r.attempt(&d, purpose, &c).await;
                        drop(permit);
                        r.record_configured(&d, purpose, &c, outcome);
                    });
                }
            }
        }
    }

    /// One attempt of a configured check.
    pub(crate) async fn attempt(&self, d: &Descriptor, purpose: Purpose, c: &Check) -> crate::health::probe::Outcome {
        use forge_catalog::health::Probe;
        let timeout = Duration::from_secs(u64::from(c.timeout_secs));
        let none: &[crate::health::secrets::ResolvedHeader] = &[];

        let secrets = match &c.probe {
            Probe::Exec(_) | Probe::Shell(_) => return command_check(d, purpose, c, timeout).await,
            Probe::Http(h) if h.headers.iter().any(|x| x.secret.is_some()) => {
                let req = forge_proto::messages::HealthSecretsRequest {
                    environment: d.environment.clone(),
                    app: d.name.clone(),
                    purpose: purpose.as_str().to_owned(),
                    check: c.name.clone(),
                    policy_revision: d.revision,
                };

                // Refused or unanswered: the check is unknown and nothing
                // is sent to its target.
                match self.secrets.resolve(req).await {
                    Ok(values) => Some(values),
                    Err(unknown) => return unknown,
                }
            }
            Probe::Http(_) | Probe::Tcp(_) => None,
        };

        let secrets = secrets.as_ref().map_or(none, |s| s.as_slice());

        crate::health::probe::run(
            &c.probe,
            timeout,
            crate::health::probe::Context { fleet: &d.fleet, secrets, published: Some(&d.published) },
        )
        .await
    }

    pub(crate) fn note_generation(&self, d: &Descriptor, generation: &str) {
        let Ok(mut g) = self.generations.lock() else { return };
        let k = (d.environment.clone(), d.name.clone());
        if g.get(&k).is_none_or(|(known, _)| known != generation) {
            g.insert(k, (generation.to_owned(), Instant::now()));
        }
    }

    pub(crate) fn generation(&self, d: &Descriptor) -> Option<(String, Instant)> {
        self.generations.lock().ok()?.get(&(d.environment.clone(), d.name.clone())).cloned()
    }

    /// The configured checks of `d` to run now. Checks that need no attempt
    /// get their state here: `disabled`, and `pending` (the startup checks
    /// haven't succeeded yet). A check this node can't run is attempted
    /// like any other; the attempt reports `unknown` with the reason.
    pub(crate) fn plan(&self, d: &Descriptor, now: Instant, due: &mut HashMap<Key, Instant>) -> Vec<(Purpose, Check)> {
        let now_ms = now_ms();
        let (generation, since) = self.generation(d).unwrap_or_else(|| (String::new(), now));
        let Ok(mut t) = self.tracked.lock() else { return Vec::new() };
        let entry = |t: &mut TrackedMap, purpose: Purpose, c: &Check| -> Key {
            let k = key_of(d, purpose, &c.name);
            let e = t.entry(k.clone()).or_insert_with(Tracked::new);
            e.fresh_for = fresh_for(c);
            e.revision = d.revision;
            k
        };

        // Startup checks that gate the others: the enabled ones. One this
        // node will never run as it is (a permanent refusal: no Landlock,
        // not Linux, no account) is no evidence and holds nothing back. One
        // that only could not run yet (a policy on its way, a busy node,
        // Forge not answering) stays `waiting` and keeps the gate shut.
        let mut started = true;

        for c in d.policy.startup.iter().filter(|c| c.enabled) {
            let k = entry(&mut t, Purpose::Startup, c);
            if let Some(e) = t.get_mut(&k) {
                if e.generation != generation || !matches!(e.state, "waiting" | "succeeded" | "exhausted" | "unknown") {
                    e.generation.clone_from(&generation);
                    e.set("waiting", "", "", now_ms);
                }

                started &= e.state == "succeeded" || (e.state == "unknown" && e.permanent);
            }
        }

        let fixed = |e: &mut Tracked, state: &'static str, reason: &str, detail: &str| {
            if e.state != state || e.reason != reason {
                e.set(state, reason, detail, now_ms);
            }

            // Keep the evidence time moving so keep-alives stay current.
            e.observed_at_ms = now_ms;
        };
        let mut run = Vec::new();

        for (purpose, c) in d.policy.checks() {
            let k = entry(&mut t, purpose, c);
            let Some(e) = t.get_mut(&k) else { continue };

            if !c.enabled {
                // Startup has no `disabled` state: a disabled startup check
                // is not reported, and gates nothing.
                if purpose != Purpose::Startup {
                    fixed(e, "disabled", "", "");
                }

                continue;
            }

            if purpose == Purpose::Startup {
                if matches!(e.state, "succeeded" | "exhausted") {
                    continue;
                }
            } else if !started {
                fixed(e, "pending", "", "waiting for the startup checks");
                continue;
            }

            if now.duration_since(since) < Duration::from_secs(u64::from(c.initial_delay_secs)) {
                continue;
            }

            if due.get(&k).is_none_or(|at| now >= *at) {
                due.insert(k, now + Duration::from_secs(u64::from(c.period_secs)));
                run.push((purpose, c.clone()));
            }
        }

        run
    }

    pub(crate) fn record_configured(
        &self,
        d: &Descriptor,
        purpose: Purpose,
        c: &Check,
        o: crate::health::probe::Outcome,
    ) {
        let generation = self.generation(d).map(|(g, _)| g).unwrap_or_default();
        let t = Thresholds { failures: c.failure_threshold, successes: c.success_threshold.max(1) };
        let Ok(mut map) = self.tracked.lock() else { return };
        let e = map.entry(key_of(d, purpose, &c.name)).or_insert_with(Tracked::new);
        e.fresh_for = fresh_for(c);
        e.revision = d.revision;
        use crate::health::probe::{Unknown, Verdict};
        let throttled = o.verdict == Verdict::Unknown && o.unknown == Unknown::Throttled;
        e.throttled = if throttled { e.throttled.saturating_add(1) } else { 0 };

        // No free place several periods in a row is a failed attempt: the
        // check did not answer in time, whatever the reason.
        let o = if throttled && e.throttled >= MAX_THROTTLED {
            crate::health::probe::Outcome::fail(
                "timeout",
                format!("not run for {} periods in a row: {}", e.throttled, o.detail),
            )
        } else {
            o
        };

        if o.verdict == Verdict::Unknown {
            // The check did not run: no failure, no success, counts start
            // over. A startup check that already ended keeps its final state.
            let ended = purpose == Purpose::Startup
                && matches!(e.state, "succeeded" | "exhausted")
                && e.generation == generation;

            if !ended {
                e.generation = generation;
                e.permanent = o.unknown == Unknown::Permanent;

                // A startup check that only could not run yet keeps waiting.
                let state = if purpose == Purpose::Startup && !e.permanent { "waiting" } else { "unknown" };
                e.set(state, o.reason, &o.detail, now_ms());
            }

            return;
        }

        e.permanent = false;
        let a = Attempt { ok: o.ok(), reason: o.reason.to_owned(), detail: o.detail, generation };

        if purpose == Purpose::Startup {
            e.apply_startup(a, now_ms(), t);
        } else {
            e.apply(a, now_ms(), t);
        }
    }

    /// Drops results of apps and checks that are gone.
    pub(crate) fn forget_missing(&self, apps: &[Descriptor]) {
        let by_app: HashMap<(&str, &str), &Descriptor> =
            apps.iter().map(|a| ((a.environment.as_str(), a.name.as_str()), a)).collect();

        if let Ok(mut t) = self.tracked.lock() {
            t.retain(|(ns, app, purpose, check), _| {
                let Some(d) = by_app.get(&(ns.as_str(), app.as_str())) else { return false };

                if check == "default" {
                    return d.default_checks && (purpose != "readiness" || !d.has_readiness);
                }

                d.policy.checks().any(|(p, c)| p.as_str() == purpose && c.name == *check)
            });
        }

        if let Ok(mut g) = self.generations.lock() {
            g.retain(|(ns, app), _| by_app.contains_key(&(ns.as_str(), app.as_str())));
        }

        // Vault values of checks that are gone or disabled leave memory
        // with them.
        self.secrets.retain(|(ns, app, purpose, check)| {
            by_app
                .get(&(ns.as_str(), app.as_str()))
                .is_some_and(|d| d.policy.checks().any(|(p, c)| c.enabled && p.as_str() == purpose && c.name == *check))
        });
    }

    pub(crate) fn record(&self, d: &Descriptor, a: Attempt) {
        let now_ms = now_ms();
        let Ok(mut t) = self.tracked.lock() else { return };
        let purposes: &[Purpose] =
            if d.has_readiness { &[Purpose::Liveness] } else { &[Purpose::Liveness, Purpose::Readiness] };

        for p in purposes {
            let e = t.entry(key_of(d, *p, "default")).or_insert_with(Tracked::new);
            e.revision = d.revision;
            e.apply(a.clone(), now_ms, DEFAULT_THRESHOLDS);
        }
    }

    /// Reports for the next heartbeat: every changed check, plus a keep-alive
    /// for checks last reported more than half their freshness ago.
    #[must_use]
    pub fn drain(&self) -> Vec<HealthReport> {
        let now = Instant::now();
        let Ok(mut t) = self.tracked.lock() else { return Vec::new() };
        let mut out = Vec::new();

        for ((environment, app, purpose, check), s) in t.iter_mut() {
            if out.len() >= MAX_HEALTH_REPORTS || s.observed_at_ms == 0 {
                continue;
            }

            let due = match &s.reported {
                None => true,
                Some((state, reason, at)) => {
                    *state != s.state || *reason != s.reason || now.duration_since(*at) >= s.fresh_for / 2
                }
            };

            if !due {
                continue;
            }

            out.push(HealthReport {
                environment: environment.clone(),
                app: app.clone(),
                purpose: purpose.clone(),
                check: check.clone(),
                state: s.state.into(),
                reason: s.reason.clone(),
                detail: s.detail.chars().take(256).collect(),
                generation: s.generation.clone(),
                observed_at_ms: s.observed_at_ms,
                fresh_for_ms: u64::try_from(s.fresh_for.as_millis()).unwrap_or(90_000),
                policy_revision: s.revision,
            });
            s.reported = Some((s.state, s.reason.clone(), now));
        }

        out
    }
}
