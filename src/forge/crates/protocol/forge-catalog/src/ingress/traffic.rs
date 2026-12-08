//! The edges' traffic log and its per-site, per-upstream rates.

use serde::{Deserialize, Serialize};

/// Where every edge logs one line per proxied request, for throughput.
pub const TRAFFIC_LOG: &str = "/var/log/nginx/forge-traffic.log";
/// The traffic log line, quoted for `log_format`. Each Forge site defines its
/// own format from it, so edges without a cluster profile log traffic too.
pub const TRAFFIC_LOG_FORMAT: &str = "'$msec $server_name $upstream_addr $request_length $bytes_sent \
     $upstream_bytes_sent $upstream_bytes_received us=$upstream_status rt=$upstream_response_time'";
/// The JSON access log line, quoted for `log_format … escape=json`.
pub const JSON_LOG_FORMAT: &str = "'{\"time\":\"$time_iso8601\",\"host\":\"$host\",\"remote\":\"$remote_addr\",\
     \"request\":\"$request\",\"status\":$status,\"bytes\":$body_bytes_sent,\"upstream\":\"$upstream_addr\",\
     \"rt\":$request_time}'";
pub(super) const TRAFFIC_LOG_CONF: &str = "log_format forge_traffic '$msec $server_name $upstream_addr $request_length $bytes_sent \
     $upstream_bytes_sent $upstream_bytes_received us=$upstream_status rt=$upstream_response_time';\n\
     access_log /var/log/nginx/forge-traffic.log forge_traffic;\n";

/// Traffic through one upstream (bytes per second over the window).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UpstreamTraffic {
    pub requests: u64,
    /// Edge → upstream (request bodies and headers).
    pub sent_bps: f64,
    /// Upstream → edge (responses).
    pub received_bps: f64,
    /// Attempts answered with a 5xx status (or none: connection failed).
    #[serde(default)]
    pub errors: u64,
    /// 95th percentile of the upstream's response time, ms (0: not logged).
    #[serde(default)]
    pub p95_ms: u64,
}

/// Traffic of one endpoint (by its first domain) on one edge.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SiteTraffic {
    pub requests: u64,
    pub rps: f64,
    /// Clients → edge.
    pub in_bps: f64,
    /// Edge → clients.
    pub out_bps: f64,
    pub upstreams: std::collections::BTreeMap<String, UpstreamTraffic>,
}

/// A tagged list from the traffic log (`us=200,` `502`) without its tag and commas.
fn tagged<'a>(xs: &[&'a str], tag: &str) -> Vec<&'a str> {
    xs.iter().map(|x| x.strip_prefix(tag).unwrap_or(x).trim_matches(',')).collect()
}

/// Sums the traffic log lines newer than `now - window` per endpoint and
/// upstream. Lines: `$msec $server_name $upstream_addr $request_length
/// $bytes_sent $upstream_bytes_sent $upstream_bytes_received
/// us=$upstream_status rt=$upstream_response_time`; on retries the upstream
/// fields are lists (`a:1, b:2`), each attempt counted separately. Lines
/// written before the status and time were logged have no `us=`/`rt=` part.
#[must_use]
pub fn traffic(log: &str, now: f64, window: f64) -> std::collections::BTreeMap<String, SiteTraffic> {
    let mut out: std::collections::BTreeMap<String, SiteTraffic> = std::collections::BTreeMap::new();
    let mut times: std::collections::BTreeMap<(String, String), Vec<u64>> = std::collections::BTreeMap::new();
    let num = |s: &str| s.trim_matches(',').parse::<f64>().unwrap_or(0.0);

    for line in log.lines() {
        let all: Vec<&str> = line.split(' ').filter(|x| !x.is_empty()).collect();
        let us_at = all.iter().position(|x| x.starts_with("us="));
        let rt_at = all.iter().position(|x| x.starts_with("rt="));
        let (f, statuses, rts): (&[&str], Vec<&str>, Vec<&str>) = match (us_at, rt_at) {
            (Some(u), Some(r)) if u < r => (&all[..u], tagged(&all[u..r], "us="), tagged(&all[r..], "rt=")),
            _ => (&all[..], Vec::new(), Vec::new()),
        };

        if f.len() < 7 {
            continue;
        }

        let t = num(f[0]);
        if t < now - window || t > now + 5.0 {
            continue;
        }

        let site = out.entry(f[1].to_owned()).or_default();
        site.requests += 1;

        // The three upstream fields are comma-separated lists of equal length;
        // the request fields are the last two before them.
        let rest = &f[2..];
        let n = (rest.len() - 2) / 3;
        if n == 0 || rest.len() != 2 + 3 * n {
            continue;
        }

        let (addrs, tail) = rest.split_at(n);
        site.in_bps += num(tail[0]);
        site.out_bps += num(tail[1]);

        for (k, a) in addrs.iter().enumerate() {
            let a = a.trim_matches(',');
            if a == "-" || a.is_empty() {
                continue;
            }

            let u = site.upstreams.entry(a.to_owned()).or_default();
            u.requests += 1;
            u.sent_bps += num(tail[2 + k]);
            u.received_bps += num(tail[2 + n + k]);

            if let Some(st) = statuses.get(k) {
                // `502`, or `-` when no answer came (connection failed).
                if st.starts_with('5') || *st == "-" {
                    u.errors += 1;
                }
            }

            if let Some(ms) = rts.get(k).and_then(|t| t.parse::<f64>().ok()) {
                times.entry((f[1].to_owned(), a.to_owned())).or_default().push((ms * 1000.0).round() as u64);
            }
        }
    }

    for ((site, addr), mut ts) in times {
        ts.sort_unstable();
        let at = (ts.len() * 95).div_ceil(100).saturating_sub(1);

        if let Some(u) = out.get_mut(&site).and_then(|s| s.upstreams.get_mut(&addr)) {
            u.p95_ms = ts.get(at).copied().unwrap_or(0);
        }
    }

    for s in out.values_mut() {
        s.rps = s.requests as f64 / window;
        s.in_bps /= window;
        s.out_bps /= window;

        for u in s.upstreams.values_mut() {
            u.sent_bps /= window;
            u.received_bps /= window;
        }
    }

    out
}
