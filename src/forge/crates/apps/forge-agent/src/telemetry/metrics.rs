//! Host resource sampling, attached to every heartbeat.

use std::collections::HashSet;
use std::time::Instant;

use forge_proto::messages::{DiskVolume, NodeMetrics};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System};

/// Keeps the previous readings so CPU and network figures are averaged over
/// the interval between two heartbeats.
#[derive(Debug)]
pub struct Sampler {
    sys: System,
    disks: Disks,
    nets: Networks,
    last: Instant,
    /// CPU and network figures of the last full interval.
    rates: Option<Rates>,
    /// When the top-process list was last attached (once a minute).
    last_top: Option<Instant>,
    /// Whether the top-process list is attached at all.
    top: bool,
    /// Why the edge's traffic could not be read last time; empty when it was.
    traffic_error: String,
}

/// What is measured over the time between two heartbeats.
#[derive(Debug, Clone, Copy)]
struct Rates {
    cpu_percent: f32,
    rx: u64,
    tx: u64,
}

/// Shortest time to measure over. A command's result is sent in a heartbeat
/// of its own, right after the last one: over a few milliseconds the figures
/// are noise, often 0 (D-342).
const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// How often the heartbeat carries the top-process list.
const TOP_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Processes per list (by CPU and by memory).
const TOP_N: usize = 10;

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    #[must_use]
    pub fn new() -> Self {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                .with_memory(MemoryRefreshKind::everything()),
        );
        Self {
            sys,
            disks: Disks::new_with_refreshed_list(),
            nets: Networks::new_with_refreshed_list(),
            last: Instant::now(),
            rates: None,
            last_top: None,
            top: true,
            traffic_error: String::new(),
        }
    }

    /// A sampler that never lists processes (`top_processes = false`).
    #[must_use]
    pub fn without_top_processes() -> Self {
        Self { top: false, ..Self::new() }
    }

    pub async fn sample(&mut self) -> NodeMetrics {
        let rates = self.rates();
        self.sys.refresh_memory();
        self.disks.refresh(true);

        // Count each device once (bind mounts and overlays repeat them).
        let mut seen = HashSet::new();
        let mut mounts = HashSet::new();
        let (mut disk_total, mut disk_avail) = (0u64, 0u64);
        let mut volumes = Vec::new();
        let mut real_totals = HashSet::new();
        let mut overlays = Vec::new();

        for d in self.disks.list() {
            let fs = d.file_system().to_string_lossy().into_owned();
            let mount = d.mount_point().to_string_lossy().into_owned();

            // Skip pseudo file systems and bind-mounted files (e.g. /etc/hosts in containers).
            if d.total_space() > 0
                && !matches!(fs.as_str(), "tmpfs" | "devtmpfs" | "squashfs" | "proc" | "sysfs" | "nsfs")
                && !mount.starts_with("/etc/")
                && !mount.starts_with("/snap/")
                && volumes.len() < 64
                && mounts.insert(mount.clone())
            {
                volumes.push(DiskVolume {
                    mount_point: mount,
                    device: d.name().to_string_lossy().into_owned(),
                    file_system: fs.clone(),
                    total_bytes: d.total_space(),
                    available_bytes: d.available_space(),
                    removable: d.is_removable(),
                });
            }

            if d.is_removable() || d.total_space() == 0 || !seen.insert((d.name().to_owned(), d.total_space())) {
                continue;
            }

            // An overlay root is a view of a disk counted below; add it only if nothing else is
            if is_overlay(&fs) {
                overlays.push((d.total_space(), d.available_space()));
                continue;
            }

            real_totals.insert(d.total_space());
            disk_total = disk_total.saturating_add(d.total_space());
            disk_avail = disk_avail.saturating_add(d.available_space());
        }

        for (total, avail) in overlays {
            if real_totals.insert(total) {
                disk_total = disk_total.saturating_add(total);
                disk_avail = disk_avail.saturating_add(avail);
            }
        }

        #[allow(clippy::cast_possible_truncation, reason = "a load average fits f32")]
        let load1 = System::load_average().one as f32;
        // In a container (or a systemd slice with a memory limit) report the
        // limit, not the host's memory.
        let (mut mem_total, mut mem_used) = (self.sys.total_memory(), self.sys.used_memory());

        if let Some(l) = self.sys.cgroup_limits()
            && l.total_memory > 0
            && l.total_memory < mem_total
        {
            mem_total = l.total_memory;
            mem_used = l.total_memory.saturating_sub(l.free_memory);
        }

        let traffic = self.route_traffic().await;

        NodeMetrics {
            cpu_percent: rates.cpu_percent,
            mem_total_bytes: mem_total,
            mem_used_bytes: mem_used,
            swap_total_bytes: self.sys.total_swap(),
            swap_used_bytes: self.sys.used_swap(),
            disk_total_bytes: disk_total,
            disk_used_bytes: disk_total.saturating_sub(disk_avail),
            net_rx_bytes_per_sec: rates.rx,
            net_tx_bytes_per_sec: rates.tx,
            load1,
            host_uptime_secs: System::uptime(),
            cpu_count: u32::try_from(self.sys.cpus().len()).unwrap_or(u32::MAX),
            volumes,
            traffic,
            traffic_error: self.traffic_error.clone(),
            top_processes: self.top_due().await,
            // Filled by the agent from the helper's container samples.
            containers: Vec::new(),
        }
    }
}

impl Sampler {
    /// CPU and network use since the last measurement, or that one's figures
    /// when it is less than [`MIN_INTERVAL`] ago (what happens until then
    /// counts in the next).
    fn rates(&mut self) -> Rates {
        let elapsed = self.last.elapsed();

        if let Some(r) = self.rates.filter(|_| elapsed < MIN_INTERVAL) {
            return r;
        }

        self.last = Instant::now();
        self.sys.refresh_cpu_usage();
        self.nets.refresh(true);

        let names: Vec<&str> = self.nets.keys().map(String::as_str).collect();
        let counted = counted_interfaces(&names, is_hardware);
        let (mut rx, mut tx) = (0u64, 0u64);

        for (name, n) in &self.nets {
            if counted.contains(&name.as_str()) {
                rx = rx.saturating_add(n.received());
                tx = tx.saturating_add(n.transmitted());
            }
        }

        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a non-negative byte rate for display"
        )]
        let per_sec = |b: u64| (b as f64 / elapsed.as_secs_f64().max(0.001)) as u64;
        let r = Rates { cpu_percent: self.sys.global_cpu_usage().clamp(0.0, 100.0), rx: per_sec(rx), tx: per_sec(tx) };
        self.rates = Some(r);

        r
    }

    /// Edge nodes: the last minute of proxied traffic. Why it cannot be read
    /// goes to Forge with the metrics, and to the log when it changes.
    async fn route_traffic(&mut self) -> Vec<forge_proto::messages::SiteTraffic> {
        let (sites, error) = match crate::fabric::traffic::last_minute().await {
            Ok(t) => (on_the_wire(t), String::new()),
            Err(e) => (Vec::new(), e.to_string()),
        };

        if !error.is_empty() && error != self.traffic_error {
            tracing::warn!(%error, "could not read the traffic of this edge");
        }

        self.traffic_error = error;

        sites
    }

    /// The top processes when a minute has passed since the last list. The
    /// scan reads all of `/proc`, so it runs off the async threads.
    async fn top_due(&mut self) -> Vec<forge_proto::messages::TopProcess> {
        if !self.top || self.last_top.is_some_and(|t| t.elapsed() < TOP_EVERY) {
            return Vec::new();
        }

        self.last_top = Some(Instant::now());

        // A scan that panicked sends no list this minute, as an empty scan would.
        tokio::task::spawn_blocking(|| crate::telemetry::processes::top(TOP_N)).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the process scan failed");
            Vec::new()
        })
    }
}

/// The interfaces that carry the node's own traffic. A packet from a
/// container also passes its `veth`, a bridge and perhaps a tunnel, so
/// adding up every interface counts it several times. With hardware
/// interfaces only those count; without any (a node that is a container
/// itself) all but loopback, bridges and tunnels.
fn counted_interfaces<'a>(names: &[&'a str], hardware: impl Fn(&str) -> bool) -> Vec<&'a str> {
    let own = |n: &&str| !n.starts_with("Loopback") && forge_catalog::fabric::offerable_interface(n);
    let real: Vec<&str> = names.iter().copied().filter(|n| hardware(n)).collect();

    if real.is_empty() { names.iter().copied().filter(own).collect() } else { real }
}

/// Whether Linux has a device behind the interface. Always `false` elsewhere.
fn is_hardware(name: &str) -> bool {
    cfg!(target_os = "linux") && std::path::Path::new("/sys/class/net").join(name).join("device").exists()
}

/// The traffic of an edge as the heartbeat carries it.
fn on_the_wire(traffic: crate::fabric::traffic::EdgeTraffic) -> Vec<forge_proto::messages::SiteTraffic> {
    // Whole bytes per second are plenty for a console figure.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to non-negative; whole bytes per second for display"
    )]
    let b = |x: f64| x.max(0.0).round() as u64;

    traffic
        .into_iter()
        .take(500)
        .map(|(site, t)| forge_proto::messages::SiteTraffic {
            site,
            requests: t.requests,
            in_bytes_per_sec: b(t.in_bps),
            out_bytes_per_sec: b(t.out_bps),
            upstreams: t
                .upstreams
                .into_iter()
                .take(200)
                .map(|(address, u)| forge_proto::messages::UpstreamTraffic {
                    address,
                    requests: u.requests,
                    sent_bytes_per_sec: b(u.sent_bps),
                    received_bytes_per_sec: b(u.received_bps),
                    errors: u.errors,
                    p95_ms: u.p95_ms,
                })
                .collect(),
        })
        .collect()
}

/// Union file systems that only layer over another mounted disk (container roots).
fn is_overlay(fs: &str) -> bool {
    matches!(fs, "overlay" | "overlayfs" | "aufs" | "fuse-overlayfs")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn samples_are_sane() {
        let mut s = Sampler::new();
        let m = s.sample().await;
        assert!(m.mem_total_bytes > 0 && m.mem_used_bytes <= m.mem_total_bytes);
        assert!((0.0..=100.0).contains(&m.cpu_percent));
        assert!(m.cpu_count > 0);
    }

    #[tokio::test]
    async fn a_heartbeat_right_after_another_keeps_its_figures() {
        let mut s = Sampler::without_top_processes();
        let _ = s.sample().await;
        s.rates = Some(Rates { cpu_percent: 12.5, rx: 700, tx: 900 });
        let m = s.sample().await;
        assert!((m.cpu_percent - 12.5).abs() < f32::EPSILON);
        assert_eq!((m.net_rx_bytes_per_sec, m.net_tx_bytes_per_sec), (700, 900));

        // A second later it measures again.
        s.last = s.last.checked_sub(MIN_INTERVAL).unwrap_or(s.last);
        let before = s.last;
        let _ = s.sample().await;
        assert!(s.last > before);
    }

    #[test]
    fn container_traffic_is_counted_once() {
        let names = ["lo", "eth0", "docker0", "br-0a1b", "veth12", "forge0", "eth1"];
        assert_eq!(counted_interfaces(&names, |n| n == "eth0"), ["eth0"]);
        assert_eq!(counted_interfaces(&names, |_| false), ["eth0", "eth1"], "a node that is a container");
        assert_eq!(counted_interfaces(&["Loopback Pseudo-Interface 1", "Ethernet"], |_| false), ["Ethernet"]);
    }
}
