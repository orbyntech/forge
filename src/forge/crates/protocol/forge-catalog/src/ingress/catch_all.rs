//! The `server` blocks that answer names no endpoint serves.
//!
//! Without them Nginx gives an unknown name, or the bare address, to the
//! first `server` block it reads: some endpoint. They are written only where
//! that first block is Forge's, so a node on which others decided this
//! already stays as it is (D-355).

use std::collections::BTreeMap;

use crate::sites::{ACME_ROOT, SITES_DIR, statements};

/// The file with the blocks. No endpoint can have this name.
pub const CATCH_ALL_CONF: &str = "/etc/nginx/forge/sites/_unknown.conf";

/// The name Forge's own edge check asks for on the bare address.
pub const HEALTH_NAME: &str = "forge-health";

/// One wildcard socket: IPv6 or not, and the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Socket {
    v6: bool,
    port: u16,
}

/// Who answers unknown names on a socket now.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Answers {
    /// A block marked `default_server`, in this file.
    Marked { file: String },
    /// The first block, because none is marked; whether it is Forge's.
    First { forge: bool },
}

/// The files of an `nginx -T` output, in the order Nginx printed them.
fn files(dump: &str) -> Vec<(&str, String)> {
    let mut out: Vec<(&str, String)> = Vec::new();

    for line in dump.lines() {
        if let Some(path) = line.strip_prefix("# configuration file ") {
            out.push((path.trim_end_matches(':'), String::new()));
        } else if let Some((_, text)) = out.last_mut().filter(|_| !line.starts_with("nginx: ")) {
            text.push_str(line);
            text.push('\n');
        }
    }

    out
}

/// The wildcard socket of a `listen` address; `None` for one address or a
/// Unix socket, which unknown names on other addresses never reach.
fn socket(address: &str) -> Option<Socket> {
    if let Ok(port) = address.parse() {
        return Some(Socket { v6: false, port });
    }

    let (host, port) = match address.strip_prefix("[::]") {
        Some(rest) => ("[::]", rest.strip_prefix(':')),
        None => address.rsplit_once(':').map_or((address, None), |(h, p)| (h, Some(p))),
    };

    let port = port.map_or(Some(80), |p| p.parse().ok())?;

    match host {
        "*" | "0.0.0.0" => Some(Socket { v6: false, port }),
        "[::]" => Some(Socket { v6: true, port }),
        _ => None,
    }
}

/// Whether `path` is one of the files `include` names (`*` stands for any
/// part of a name).
fn included(include: &str, path: &str) -> bool {
    let full = if include.starts_with('/') { include.to_owned() } else { format!("/etc/nginx/{include}") };
    let mut rest = path;
    let mut parts = full.split('*');

    let Some(after) = parts.next().and_then(|p| rest.strip_prefix(p)) else { return false };
    rest = after;
    let mut parts = parts.peekable();

    if parts.peek().is_none() {
        return rest.is_empty();
    }

    while let Some(part) = parts.next() {
        let found = if parts.peek().is_none() { rest.strip_suffix(part).map(str::len) } else { rest.find(part) };
        let Some(at) = found.filter(|at| !rest[..*at].contains('/')) else { return false };
        rest = &rest[at + part.len()..];
    }

    true
}

/// A file of the node that this parser cannot read: nobody knows who answers
/// unknown names there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableConfig(pub String);

impl std::fmt::Display for UnreadableConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Forge cannot read {}, which has `listen` lines", self.0)
    }
}

impl std::error::Error for UnreadableConfig {}

/// Reads the `listen` lines in the order Nginx does: an included file comes
/// where its `include` stands.
struct Reader<'a> {
    files: Vec<(&'a str, String)>,
    read: Vec<bool>,
    out: BTreeMap<Socket, Answers>,
}

impl Reader<'_> {
    /// Reads file `n` and what it includes.
    fn read(&mut self, n: usize) -> Result<(), UnreadableConfig> {
        if self.read.get_mut(n).is_none_or(|read| std::mem::replace(read, true)) {
            return Ok(());
        }

        let Some((path, text)) = self.files.get(n).map(|(p, t)| (*p, t)) else { return Ok(()) };

        if path == CATCH_ALL_CONF {
            return Ok(());
        }

        let forge = path.starts_with(SITES_DIR);

        let Ok(found) = statements(text) else {
            return if text.contains("listen") { Err(UnreadableConfig(path.to_owned())) } else { Ok(()) };
        };

        for s in found {
            let [name, first, options @ ..] = s.words.as_slice() else { continue };

            if name == "include" {
                let hits: Vec<usize> = (0..self.files.len()).filter(|i| included(first, self.files[*i].0)).collect();
                hits.into_iter().try_for_each(|i| self.read(i))?;
            }

            let listens = name == "listen" && s.parent.as_deref() == Some("server");
            let Some(at) = listens.then_some(first).and_then(|a| socket(a)) else { continue };

            if options.iter().any(|o| o == "default_server" || o == "default") {
                self.out.insert(at, Answers::Marked { file: path.to_owned() });
            } else {
                self.out.entry(at).or_insert(Answers::First { forge });
            }
        }

        Ok(())
    }
}

/// Who answers unknown names per socket.
fn answers(dump: &str) -> Result<BTreeMap<Socket, Answers>, UnreadableConfig> {
    answers_in(files(dump))
}

fn answers_in(files: Vec<(&str, String)>) -> Result<BTreeMap<Socket, Answers>, UnreadableConfig> {
    let count = files.len();
    let mut reader = Reader { read: vec![false; count], files, out: BTreeMap::new() };
    (0..count).try_for_each(|n| reader.read(n))?;

    Ok(reader.out)
}

/// The certificate and key an endpoint of Forge serves, for an Nginx that
/// cannot refuse a handshake without one.
fn a_certificate(dump: &str) -> Option<(String, String)> {
    files(dump).into_iter().filter(|(p, _)| p.starts_with(SITES_DIR) && *p != CATCH_ALL_CONF).find_map(|(_, text)| {
        let value = |name: &str| {
            let line = text.lines().find_map(|l| l.trim_start().strip_prefix(name)?.strip_prefix(' '))?;
            Some(line.trim_end_matches(';').to_owned())
        };

        Some((value("ssl_certificate")?, value("ssl_certificate_key")?))
    })
}

/// Whether `nginx -v` names a version with `ssl_reject_handshake` (1.19.4).
#[must_use]
pub fn rejects_handshakes(version: &str) -> bool {
    let Some(v) = version.split("nginx/").nth(1) else { return false };
    let parts: Vec<u32> = v
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()
        .unwrap_or("")
        .split('.')
        .filter_map(|p| p.parse().ok())
        .collect();

    parts.as_slice() >= [1, 19, 4].as_slice()
}

/// The blocks this node needs for ports 80 and 443, from the output of
/// `nginx -T`. `None` when it needs none: nothing of Forge's would answer an
/// unknown name.
pub fn catch_all(dump: &str, rejects: bool) -> Result<Option<String>, UnreadableConfig> {
    let answers = answers(dump)?;
    let ours = |v6: bool, port: u16| answers.get(&Socket { v6, port }) == Some(&Answers::First { forge: true });
    let listen = |port: u16, options: &str| {
        [(false, format!("{port}")), (true, format!("[::]:{port}"))]
            .into_iter()
            .filter(|(v6, _)| ours(*v6, port))
            .map(|(_, a)| format!("    listen {a}{options};\n"))
            .collect::<String>()
    };
    let mut out = String::new();
    let http = listen(80, " default_server");

    if !http.is_empty() {
        out.push_str(&format!(
            "server {{\n{http}    server_name _;\n    access_log off;\n\
             \x20   location ^~ /.well-known/acme-challenge/ {{\n        root {ACME_ROOT};\n    }}\n\
             \x20   location / {{\n        return 444;\n    }}\n}}\n\
             # Forge checks each edge on its bare address with this name.\n\
             server {{\n{}    server_name {HEALTH_NAME};\n    access_log off;\n    return 204;\n}}\n",
            listen(80, "")
        ));
    }

    let https = listen(443, " ssl http2 default_server");
    let certificate = a_certificate(dump);

    if !https.is_empty() && (rejects || certificate.is_some()) {
        let refuse = match certificate.filter(|_| !rejects) {
            // An older Nginx has to finish the handshake before it can hang up.
            Some((crt, key)) => {
                format!("    ssl_certificate {crt};\n    ssl_certificate_key {key};\n    return 444;\n")
            }
            None => "    ssl_reject_handshake on;\n".to_owned(),
        };

        out.push_str(&format!(
            "server {{\n{https}    server_name _;\n    access_log off;\n    ssl_protocols TLSv1.2 TLSv1.3;\n{refuse}}}\n"
        ));
    }

    if out.is_empty() {
        return Ok(None);
    }

    Ok(Some(format!(
        "# Managed by Orbyn Forge — refuses names no endpoint serves. To let an endpoint answer them,\n\
             # turn on \"Answer unknown names\" on that endpoint. To use a default_server of your own,\n\
             # delete this file: Forge does not write it again while yours is there.\n{out}"
    )))
}

/// The file in which a block other than those of the endpoint file `own`
/// already answers unknown names on one of `ports`, from the output of
/// `nginx -T`. Nginx refuses a second one.
pub fn default_elsewhere(dump: &str, own: &str, ports: &[u16]) -> Result<Option<String>, UnreadableConfig> {
    // Without the endpoint's own file, so that it does not hide another.
    let count = |(path, _): &(&str, String)| *path != own;
    let answers = answers_in(files(dump).into_iter().filter(count).collect())?;

    Ok(answers.into_iter().find_map(|(at, who)| match who {
        Answers::Marked { file } if ports.contains(&at.port) => Some(file),
        _ => None,
    }))
}

/// The files whose sites are not Forge's: what a setting for the whole
/// Nginx of this node changes too.
#[must_use]
pub fn other_sites(dump: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    for (path, text) in files(dump) {
        if path.starts_with(SITES_DIR) || path == super::GLOBAL_CONF {
            continue;
        }

        // An unreadable file is somebody's own as well: name the file.
        let Ok(found) = statements(&text) else {
            out.push(path.to_owned());
            continue;
        };

        let names = found
            .iter()
            .filter(|s| s.parent.as_deref() == Some("server") && s.words[0] == "server_name")
            .flat_map(|s| &s.words[1..])
            .filter(|n| !matches!(n.as_str(), "_" | "" | "localhost"));

        out.extend(names.cloned());
    }

    out.sort();
    out.dedup();

    out
}

#[cfg(test)]
#[path = "catch_all_tests.rs"]
mod tests;
