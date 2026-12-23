use std::time::{Duration, Instant};

use super::{UsageSource, cpu_rate};
use crate::embedded::ProcessUsage;

const fn usage(cpu_usec: u64) -> Option<ProcessUsage> {
    Some(ProcessUsage { memory_bytes: 1, cpu_usec })
}

#[test]
fn cpu_rate_is_cpu_seconds_per_second() {
    let then = Instant::now();
    let now = then + Duration::from_secs(10);

    let rate = cpu_rate(Some((then, 1_000_000)), usage(6_000_000), now).unwrap();
    assert!((rate - 0.5).abs() < 1e-9, "5 CPU seconds over 10 s: {rate}");
    assert_eq!(cpu_rate(None, usage(6_000_000), now), None, "the first sample has nothing to compare with");
    assert_eq!(cpu_rate(Some((then, 9_000_000)), usage(1_000_000), now), None, "a restarted process");
    assert_eq!(cpu_rate(Some((then, 1)), None, now), None, "nothing read");
}

/// In-process DuckDB reports this worker's own usage, so the console shows
/// CPU and memory while the worker runs (it showed "—" before).
#[test]
fn in_process_engine_reads_this_process() {
    let (usage, cpus) = UsageSource::InProcess { pid: std::process::id(), threads: 2 }.read();
    assert_eq!(cpus, Some(2), "the DuckDB thread count");
    assert!(cfg!(not(target_os = "linux")) || usage.is_some_and(|u| u.memory_bytes > 0), "{usage:?}");
}
