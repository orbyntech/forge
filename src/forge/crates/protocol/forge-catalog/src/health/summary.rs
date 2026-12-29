//! Plain-language summaries of checks.

use super::*;

/// A plain-language summary of a check, from the same typed state the
/// console edits ("Check GET /health/ready on port 8080 every 10 s…").
#[must_use]
pub fn summary(purpose: Purpose, c: &Check) -> String {
    let what = match &c.probe {
        Probe::Http(h) => {
            let method = match h.method {
                Method::Get => "GET",
                Method::Head => "HEAD",
            };

            let scheme = match h.scheme {
                Scheme::Http => "http",
                Scheme::Https => "https",
            };

            if h.host.is_empty() {
                format!("Check {method} {} on the node's port {} ({scheme})", h.path, h.port)
            } else {
                format!("Check {method} {scheme}://{}:{}{}", h.host, h.port, h.path)
            }
        }
        Probe::Tcp(t) => {
            let host = if t.host.is_empty() { "the node's" } else { &t.host };
            format!("Open a TCP connection to {host} port {}", t.port)
        }
        Probe::Exec(e) => format!("Run `{}` as the app's account", e.argv.first().map_or("", String::as_str)),
        Probe::Shell(s) => format!(
            "Run a {} script as the app's account",
            match s.interpreter {
                Interpreter::Sh => "sh",
                Interpreter::Bash => "bash",
            }
        ),
    };

    let n = |k: u32, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
    let delay =
        if c.initial_delay_secs > 0 { format!(", starting after {} s", c.initial_delay_secs) } else { String::new() };

    let fail = match purpose {
        Purpose::Startup => format!(
            "Give up after {} (the startup budget); readiness and liveness wait until it succeeds",
            n(c.failure_threshold, "failure", "failures")
        ),
        Purpose::Readiness => format!(
            "Mark unready after {}; ready again after {}",
            n(c.failure_threshold, "failure", "consecutive failures"),
            n(c.success_threshold, "success", "successes")
        ),
        Purpose::Liveness => {
            format!(
                "Report not live after {}. Do not restart",
                n(c.failure_threshold, "failure", "consecutive failures")
            )
        }
    };

    format!("{what} every {} s (timeout {} s){delay}. {fail}.", c.period_secs, c.timeout_secs)
}
