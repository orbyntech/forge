//! Resource samples of the running containers, with rates.

use std::time::Instant;

use serde_json::Value;

use super::collector::{Collector, QUICK};
use super::docker_api::Listed;
use super::{Meta, Sample};

/// Counters of the previous sample, for rates.
#[derive(Debug, Clone, Copy)]
pub(super) struct Counters {
    at: Instant,
    rx: u64,
    tx: u64,
    read: u64,
    write: u64,
}

impl Collector {
    /// Samples every running, not excluded container (bounded).
    pub(super) async fn sample(&self, exclude: &[String]) {
        let Ok((200, body)) = crate::docker::call_at(&self.socket, "GET", "/containers/json", None, QUICK).await else {
            return;
        };

        let Ok(running) = serde_json::from_slice::<Vec<Listed>>(&body) else { return };
        let mut out = Vec::new();

        for c in running.into_iter().take(forge_proto::messages::MAX_CONTAINER_SAMPLES) {
            if !crate::helper::valid_container_id(&c.id) {
                continue;
            }

            let Ok(Some(i)) = self.inspect(&c.id).await else { continue };
            if i.excluded(exclude) {
                continue;
            }

            let path = format!("/containers/{}/stats?stream=false", c.id);

            let Ok((200, raw)) = crate::docker::call_at(&self.socket, "GET", &path, None, QUICK).await else {
                continue;
            };

            let Ok(stats) = serde_json::from_slice::<Value>(&raw) else { continue };
            let meta = i.meta();
            let now = Counters { at: Instant::now(), ..counters(&stats) };
            let prev = self.with(|s| s.counters.insert(meta.id.clone(), now));
            out.push(sample(meta, i.restarts, &stats, prev, now));
        }

        self.with(|s| s.samples = out);
    }
}

fn u(s: &Value, p: &str) -> u64 {
    s.pointer(p).and_then(Value::as_u64).unwrap_or(0)
}

/// Network and block-device byte counters of a stats answer.
fn counters(s: &Value) -> Counters {
    let (mut rx, mut tx) = (0u64, 0u64);

    if let Some(nets) = s.get("networks").and_then(Value::as_object) {
        for n in nets.values() {
            rx = rx.saturating_add(u(n, "/rx_bytes"));
            tx = tx.saturating_add(u(n, "/tx_bytes"));
        }
    }

    let (mut read, mut write) = (0u64, 0u64);

    for e in s.pointer("/blkio_stats/io_service_bytes_recursive").and_then(Value::as_array).into_iter().flatten() {
        match e.get("op").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref() {
            Some("read") => read = read.saturating_add(u(e, "/value")),
            Some("write") => write = write.saturating_add(u(e, "/value")),
            _ => {}
        }
    }

    Counters { at: Instant::now(), rx, tx, read, write }
}

fn sample(meta: Meta, restarts: u32, s: &Value, prev: Option<Counters>, now: Counters) -> Sample {
    let rate = |a: u64, b: u64| match prev {
        Some(p) => {
            let secs = now.at.duration_since(p.at).as_secs_f64();
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "a byte rate; counters that went back (restart) give 0"
            )]
            if secs > 0.0 { (b.saturating_sub(a) as f64 / secs) as u64 } else { 0 }
        }
        None => 0,
    };

    let usage = u(s, "/memory_stats/usage");

    // The page cache Docker's CLI leaves out (cgroup v2, then v1).
    let cache = s
        .pointer("/memory_stats/stats/inactive_file")
        .or_else(|| s.pointer("/memory_stats/stats/total_inactive_file"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    #[allow(clippy::cast_possible_truncation, reason = "a percentage fits f32")]
    let cpu = crate::docker::stats_cpu_percent(s) as f32;
    Sample {
        container: meta,
        cpu_percent: cpu,
        mem_used: usage.saturating_sub(cache),
        mem_limit: u(s, "/memory_stats/limit"),
        rx_per_sec: rate(prev.map_or(0, |p| p.rx), now.rx),
        tx_per_sec: rate(prev.map_or(0, |p| p.tx), now.tx),
        read_per_sec: rate(prev.map_or(0, |p| p.read), now.read),
        write_per_sec: rate(prev.map_or(0, |p| p.write), now.write),
        restarts,
    }
}
