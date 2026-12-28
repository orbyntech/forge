//! CPU use of each process between two readings of its total CPU time.
//!
//! Every reader keeps its own [`Usage`]: the live list reads every few
//! seconds and the node history once a minute, and neither may shorten the
//! time the other one measures over.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// One process as read: its id, start time (epoch seconds) and total CPU
/// time (ms).
#[derive(Debug, Clone, Copy)]
pub(super) struct Reading {
    pub(super) pid: u32,
    pub(super) started: u64,
    pub(super) cpu_ms: u64,
}

/// The last reading and the use since the one before it.
#[derive(Debug, Default)]
pub(super) struct Usage {
    at: Option<Instant>,
    /// Start time and total CPU time by process id.
    last: HashMap<u32, (u64, u64)>,
    percent: HashMap<u32, f32>,
}

impl Usage {
    /// How long ago the last reading was. `None` before the first.
    pub(super) fn age(&self, now: Instant) -> Option<Duration> {
        self.at.map(|at| now.saturating_duration_since(at))
    }

    /// Takes a new reading. A process that was not there last time (or whose
    /// id was used by another one) started since, so all its CPU time counts.
    /// `max` is the most a process can use: 100 per core.
    pub(super) fn read(&mut self, now: Instant, max: f32, processes: impl Iterator<Item = Reading>) {
        let elapsed = self.age(now).map(|d| d.as_secs_f32()).filter(|s| *s > 0.0);
        let mut last = HashMap::with_capacity(self.last.len());
        self.percent.clear();

        for r in processes {
            if let Some(elapsed) = elapsed {
                let before = self.last.get(&r.pid).filter(|(started, _)| *started == r.started).map_or(0, |(_, c)| *c);

                let used = Duration::from_millis(r.cpu_ms.saturating_sub(before)).as_secs_f32();
                self.percent.insert(r.pid, (used * 100.0 / elapsed).min(max));
            }

            last.insert(r.pid, (r.started, r.cpu_ms));
        }

        self.last = last;
        self.at = Some(now);
    }

    /// The process's CPU use between the last two readings, in percent of
    /// one core. 0 when there was only one reading.
    pub(super) fn percent(&self, pid: u32) -> f32 {
        self.percent.get(&pid).copied().unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, started: u64, cpu_ms: u64) -> Reading {
        Reading { pid, started, cpu_ms }
    }

    /// A start time every test can count from.
    fn start() -> Instant {
        std::time::Instant::now()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn use_is_the_cpu_time_since_the_last_reading() {
        let (mut u, t) = (Usage::default(), start());
        assert!(u.age(t).is_none());
        u.read(t, 800.0, [p(1, 10, 5_000)].into_iter());
        assert!(close(u.percent(1), 0.0), "one reading says nothing yet");

        u.read(t + Duration::from_secs(2), 800.0, [p(1, 10, 6_000)].into_iter());
        assert!(close(u.percent(1), 50.0));
        assert!(close(u.percent(99), 0.0), "unknown process");

        // Four cores for two seconds, and never more than the machine has.
        u.read(t + Duration::from_secs(4), 800.0, [p(1, 10, 14_000)].into_iter());
        assert!(close(u.percent(1), 400.0));
        u.read(t + Duration::from_secs(6), 800.0, [p(1, 10, 94_000)].into_iter());
        assert!(close(u.percent(1), 800.0));
    }

    #[test]
    fn a_process_started_since_counts_in_full_also_with_a_reused_id() {
        let (mut u, t) = (Usage::default(), start());
        u.read(t, 800.0, [p(1, 10, 90_000), p(2, 10, 100)].into_iter());
        u.read(t + Duration::from_secs(1), 800.0, [p(1, 77, 300), p(3, 77, 200)].into_iter());
        assert!(close(u.percent(1), 30.0), "another process now has id 1");
        assert!(close(u.percent(3), 20.0));
        assert!(close(u.percent(2), 0.0), "it ended");
    }

    #[test]
    fn two_readers_do_not_disturb_each_other() {
        let (mut live, mut minute, t) = (Usage::default(), Usage::default(), start());
        let at = |s: u64| [p(1, 10, s * 1_000)].into_iter();
        live.read(t, 100.0, at(0));
        minute.read(t, 100.0, at(0));

        // A process that always uses one core: both say so, however close
        // the other one's reading was.
        for s in 1..60 {
            live.read(t + Duration::from_secs(s), 100.0, at(s));
            assert!(close(live.percent(1), 100.0));
        }

        minute.read(t + Duration::from_secs(60), 100.0, at(60));
        assert!(close(minute.percent(1), 100.0));
    }
}
