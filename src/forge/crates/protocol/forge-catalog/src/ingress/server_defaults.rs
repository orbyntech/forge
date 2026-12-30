//! The profile's Nginx settings inside Forge's own `server` blocks.
//!
//! They used to be written at `http {}` level, where they also changed the
//! sites of others on the same node (D-355). The node keeps the settings and
//! adds them to each of its endpoint files.

use std::collections::BTreeSet;

use super::NginxSettings;

/// Where a node keeps the settings of its profile for the next endpoint.
pub const PROFILE_SETTINGS: &str = "/etc/nginx/forge/profile.json";

const BEGIN: &str = "    # Cluster ingress profile (begin)";
const END: &str = "    # Cluster ingress profile (end)";
const HSTS: &str = "Strict-Transport-Security";

/// The directives directly inside a rendered `server` block: Forge writes
/// them with four spaces.
fn own_directives(block: &[&str]) -> BTreeSet<String> {
    block
        .iter()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| !l.starts_with([' ', '}', '#']))
        .filter_map(|l| l.split([' ', ';']).next())
        .map(str::to_owned)
        .collect()
}

impl NginxSettings {
    /// `(directive, line)` for a `server` block; `hsts` where the header is
    /// wanted and missing.
    fn server_lines(&self, hsts: bool) -> Vec<(&'static str, String)> {
        let on = |b: bool| if b { "on" } else { "off" };
        let mut out = vec![
            ("keepalive_timeout", format!("keepalive_timeout {}s;", self.keepalive_timeout_s)),
            ("proxy_read_timeout", format!("proxy_read_timeout {}s;", self.proxy_read_timeout_s)),
            ("server_tokens", format!("server_tokens {};", on(self.server_tokens))),
        ];

        if self.gzip {
            out.extend([
                ("gzip", "gzip on;".to_owned()),
                ("gzip_proxied", "gzip_proxied any;".to_owned()),
                (
                    "gzip_types",
                    "gzip_types text/css application/javascript application/json image/svg+xml text/plain;".to_owned(),
                ),
            ]);
        }

        if hsts {
            // The app's own header would come on top of this one.
            out.push(("", format!("proxy_hide_header {HSTS};")));
            out.push(("", format!("add_header {HSTS} \"max-age=31536000\" always;")));
        }

        if !self.real_ip_from.is_empty() {
            out.extend(self.real_ip_from.iter().map(|c| ("set_real_ip_from", format!("set_real_ip_from {c};"))));
            out.push(("real_ip_header", "real_ip_header X-Forwarded-For;".to_owned()));
            out.push(("real_ip_recursive", "real_ip_recursive on;".to_owned()));
        }

        if self.rate_limit > 0 {
            out.push((
                "limit_req",
                format!("limit_req zone=forge_global burst={} nodelay;", self.rate_limit.saturating_mul(2)),
            ));
        }

        out
    }
}

/// The endpoint file `conf` with the settings of `profile` in each `server`
/// block, or without any (`None`). What the endpoint or its `custom`
/// configuration sets itself stays: Nginx refuses the same directive twice.
/// Running it again changes nothing.
#[must_use]
pub fn with_profile(conf: &str, custom: &str, profile: Option<&NginxSettings>) -> String {
    let mut inside = false;
    let lines: Vec<&str> = conf
        .lines()
        .filter(|l| {
            let marker = *l == BEGIN || *l == END;
            inside = (inside || *l == BEGIN) && *l != END;

            !inside && !marker
        })
        .collect();
    let custom_hsts = custom.to_ascii_lowercase().contains(&HSTS.to_ascii_lowercase());
    let custom = crate::sites::custom_directives(custom);
    let mut out = String::with_capacity(conf.len() + 512);
    let mut added = false;

    for (n, line) in lines.iter().enumerate() {
        if *line == "server {" {
            added = false;
        }

        out.push_str(line);
        out.push('\n');

        let Some(profile) = profile.filter(|_| !added && line.starts_with("    server_name ")) else { continue };

        // From this block's first line to its last.
        let start = lines[..n].iter().rposition(|l| *l == "server {").unwrap_or(0);
        let end = lines[n..].iter().position(|l| *l == "}").map_or(lines.len(), |e| n + e);
        let block = &lines[start..end];
        let mut own = own_directives(block);
        own.extend(custom.iter().cloned());
        let tls = block.iter().any(|l| l.trim_start().starts_with("listen ") && l.contains(" ssl"));
        let hsts = profile.hsts && tls && !custom_hsts && !block.iter().any(|l| l.contains(HSTS));

        out.push_str(BEGIN);
        out.push('\n');

        for (_, text) in profile.server_lines(hsts).iter().filter(|(name, _)| !own.contains(*name)) {
            out.push_str(&format!("    {text}\n"));
        }

        out.push_str(END);
        out.push('\n');
        added = true;
    }

    out
}

#[cfg(test)]
#[path = "server_defaults_tests.rs"]
mod tests;
