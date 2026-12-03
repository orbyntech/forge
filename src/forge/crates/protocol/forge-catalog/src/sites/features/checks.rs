//! Validation of codes, URLs, paths, folders, extensions and addresses.

use super::*;

pub(crate) fn valid_code(code: u16) -> Result<(), String> {
    if matches!(code, 301 | 302 | 307 | 308) { Ok(()) } else { Err("redirect code: 301, 302, 307 or 308".into()) }
}

/// `http(s)://host[:port][/path]` with no characters nginx would read as syntax.
pub fn valid_url(u: &str) -> Result<(), String> {
    let rest = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"));
    let ok = rest.is_some_and(|r| {
        let (authority, path) = r.split_once('/').map_or((r, ""), |(a, p)| (a, p));
        let (host, port) = authority.rsplit_once(':').map_or((authority, None), |(h, p)| (h, Some(p)));
        let host_ok = super::valid_domain(host) || host.parse::<std::net::Ipv4Addr>().is_ok() || host == "localhost";
        let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0));
        let path_ok = path.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'/' | b'.' | b'-' | b'_' | b'~' | b'%' | b'?' | b'=' | b'&' | b'+' | b'#')
        });
        u.len() <= 2048 && host_ok && port_ok && path_ok
    });

    if ok { Ok(()) } else { Err(format!("`{u}` is not a URL (https://host[:port][/path])")) }
}

/// A rule path: prefix and exact paths are plain URI paths; a regex may not
/// contain whitespace, quotes, `;`, braces or a trailing backslash.
pub(crate) fn valid_path(p: &str, kind: MatchKind) -> Result<(), String> {
    let ok = match kind {
        MatchKind::Prefix | MatchKind::Exact => {
            p.starts_with('/')
                && p.len() <= 512
                && !p.split('/').any(|s| s == "..")
                && p.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'~' | b'%' | b'@' | b'+')
                })
        }
        MatchKind::Regex => {
            !p.is_empty()
                && p.len() <= 512
                && !p.ends_with('\\')
                && !p.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | ';' | '{' | '}'))
        }
    };

    if ok { Ok(()) } else { Err(format!("invalid path `{p}`")) }
}

/// An absolute directory without `..`, `//` or characters nginx would parse.
pub fn valid_dir(d: &str) -> Result<(), String> {
    let ok = d.starts_with('/')
        && d.len() > 1
        && d.len() <= 1024
        && !d.contains("//")
        && !d.split('/').any(|s| s == ".." || s == ".")
        && d.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'@' | b'+'));
    if ok { Ok(()) } else { Err(format!("`{d}` is not an absolute directory path")) }
}

pub(crate) fn valid_extensions(exts: &[String]) -> Result<(), String> {
    if exts.len() > 50 {
        return Err("at most 50 file types".into());
    }

    match exts.iter().find(|e| e.is_empty() || e.len() > 10 || !e.bytes().all(|b| b.is_ascii_alphanumeric())) {
        Some(e) => Err(format!("file type `{e}`: letters and digits, without the dot")),
        None => Ok(()),
    }
}

pub(crate) fn valid_ip_or_cidr(s: &str) -> bool {
    let (ip, bits) = s.split_once('/').map_or((s, None), |(a, b)| (a, Some(b)));
    match ip.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(_)) => bits.is_none_or(|b| b.parse::<u8>().is_ok_and(|b| b <= 32)),
        Ok(std::net::IpAddr::V6(_)) => bits.is_none_or(|b| b.parse::<u8>().is_ok_and(|b| b <= 128)),
        Err(_) => false,
    }
}

/// `(a|b|c)` for a regex over validated extensions.
pub(crate) fn ext_group(exts: &[String]) -> String {
    format!("({})", exts.join("|"))
}

pub(crate) fn validate_features(
    cache: Option<&CacheSpec>,
    gzip: Option<&GzipSpec>,
    access: &AccessSpec,
) -> Result<(), String> {
    if let Some(c) = cache {
        c.validate()?;
    }

    if let Some(g) = gzip {
        g.validate()?;
    }

    access.validate()
}
