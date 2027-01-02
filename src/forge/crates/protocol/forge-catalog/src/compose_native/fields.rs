//! The other service fields: environment, command, ports, volumes, health checks and more.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::apps::HealthCheck;
use crate::container_opts::{Device, Tmpfs, Ulimit};

use super::*;

pub(crate) fn environment(v: &Value, path: &str) -> Res<Vec<(String, String)>> {
    match v {
        Value::Object(m) => m
            .iter()
            .map(|(k, x)| {
                if x.is_null() {
                    return Err(err(&format!("{path}.{k}"), "give a value: Forge does not read the shell environment"));
                }

                Ok((k.clone(), string(x, &format!("{path}.{k}"))?))
            })
            .collect(),
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let p = format!("{path}[{i}]");
                let s = string(e, &p)?;

                s.split_once('=')
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .ok_or_else(|| err(&p, "`KEY=value`: Forge does not read the shell environment"))
            })
            .collect(),
        _ => Err(err(path, "a mapping or a list of KEY=value")),
    }
}

pub(crate) fn command(v: &Value, path: &str) -> Res<String> {
    match v {
        Value::Array(a) => {
            let words: Vec<String> =
                a.iter().enumerate().map(|(i, w)| string(w, &format!("{path}[{i}]"))).collect::<Res<_>>()?;

            Ok(words.iter().map(|w| shell_quote(w)).collect::<Vec<_>>().join(" "))
        }
        _ => string(v, path),
    }
}

pub(crate) fn entrypoint(v: &Value, path: &str) -> Res<String> {
    match v {
        Value::Array(a) => {
            let words: Vec<String> =
                a.iter().enumerate().map(|(i, w)| string(w, &format!("{path}[{i}]"))).collect::<Res<_>>()?;

            if words.iter().any(|w| w.is_empty() || w.contains(char::is_whitespace)) {
                return Err(err(path, "entrypoint words may not be empty or contain spaces"));
            }

            Ok(words.join(" "))
        }
        _ => string(v, path),
    }
}

/// `word` for `/bin/sh`: as is when it is plain, else single-quoted.
pub(crate) fn shell_quote(word: &str) -> String {
    let plain = !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphanumeric() || b"_./:=@%+,-".contains(&b));

    if plain { word.to_owned() } else { format!("'{}'", word.replace('\'', r"'\''")) }
}

pub(crate) fn port(v: &Value, path: &str) -> Res<String> {
    if let Some(m) = v.as_object() {
        let mut target = None;
        let mut published = None;
        let mut proto = "tcp".to_owned();
        let mut ip = String::new();

        for (k, x) in m {
            let p = format!("{path}.{k}");

            match k.as_str() {
                "target" => target = Some(uint(x, &p)?),
                "published" => published = Some(string(x, &p)?),
                "protocol" => proto = string(x, &p)?,
                "host_ip" => ip = string(x, &p)?,
                "mode" if x.as_str() == Some("host") => {}
                "mode" => return Err(err(&p, "only host: Forge has no routing mesh")),
                _ => return Err(err(&p, "unknown key; see the services file reference")),
            }
        }

        let target = target.ok_or_else(|| err(&format!("{path}.target"), "required"))?;
        let published =
            published.ok_or_else(|| err(&format!("{path}.published"), "required: Forge has no routing mesh"))?;
        let host = if ip.is_empty() { published } else { format!("{ip}:{published}") };
        let suffix = if proto == "tcp" { String::new() } else { format!("/{proto}") };

        return Ok(format!("{host}:{target}{suffix}"));
    }

    let s = string(v, path)?;
    let body = s.split_once('/').map_or(s.as_str(), |(b, _)| b);

    if body.contains('-') {
        return Err(err(path, "port ranges are not supported"));
    }

    if !body.contains(':') {
        return Err(err(path, "publish as host:container (Forge has no routing mesh)"));
    }

    Ok(s.strip_suffix("/tcp").map_or_else(|| s.clone(), str::to_owned))
}

/// What a `volumes` entry becomes.
pub(crate) enum Mount {
    Volume(String),
    Tmpfs(Tmpfs),
}

pub(crate) fn volume(v: &Value, path: &str) -> Res<Mount> {
    if let Some(m) = v.as_object() {
        let mut kind = String::new();
        let mut source = String::new();
        let mut target = String::new();
        let mut read_only = false;
        let mut size_mb = 0;

        for (k, x) in m {
            let p = format!("{path}.{k}");

            match k.as_str() {
                "type" => kind = string(x, &p)?,
                "source" => source = string(x, &p)?,
                "target" => target = string(x, &p)?,
                "read_only" => read_only = boolean(x, &p)?,
                "tmpfs" => {
                    for (tk, tv) in x.as_object().ok_or_else(|| err(&p, "a mapping"))? {
                        if tk != "size" {
                            return Err(err(&format!("{p}.{tk}"), "only size is supported"));
                        }

                        size_mb = memory_mb(tv, &format!("{p}.size"))?;
                    }
                }
                _ => return Err(err(&p, "unknown key; see the services file reference")),
            }
        }

        if target.is_empty() {
            return Err(err(&format!("{path}.target"), "required"));
        }

        return match kind.as_str() {
            "tmpfs" => Ok(Mount::Tmpfs(Tmpfs { target, size_mb })),
            "bind" | "volume" => {
                let s = format!("{source}:{target}{}", if read_only { ":ro" } else { "" });

                short_volume(&s, path).map(Mount::Volume)
            }
            _ => Err(err(&format!("{path}.type"), "bind, volume or tmpfs")),
        };
    }

    short_volume(&string(v, path)?, path).map(Mount::Volume)
}

pub(crate) fn short_volume(s: &str, path: &str) -> Res<String> {
    let source = s.split(':').next().unwrap_or_default();

    if !s.contains(':') || source.is_empty() {
        return Err(err(path, "anonymous volumes are not supported: name the volume (`data:/path`)"));
    }

    if source.starts_with('.') || source.starts_with('~') {
        return Err(err(path, "relative host paths are not supported: use an absolute path"));
    }

    Ok(s.strip_suffix(":rw").unwrap_or(s).to_owned())
}

pub(crate) fn healthcheck(v: &Value, path: &str) -> Res<Option<HealthCheck>> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;
    let mut hc = HealthCheck {
        command: String::new(),
        interval_secs: 30,
        timeout_secs: 5,
        retries: 3,
        start_period_secs: 0,
        start_interval_secs: 0,
    };
    let mut disabled = false;

    for (k, x) in m {
        let p = format!("{path}.{k}");

        match k.as_str() {
            "test" => match x {
                Value::Array(a) => {
                    let words: Vec<String> =
                        a.iter().enumerate().map(|(i, w)| string(w, &format!("{p}[{i}]"))).collect::<Res<_>>()?;

                    match words.split_first() {
                        Some((first, _)) if first == "NONE" => disabled = true,
                        Some((first, rest)) if first == "CMD-SHELL" => hc.command = rest.join(" "),
                        Some((first, rest)) if first == "CMD" => {
                            hc.command = rest.iter().map(|w| shell_quote(w)).collect::<Vec<_>>().join(" ");
                        }
                        _ => return Err(err(&p, "a command, or a list starting with CMD, CMD-SHELL or NONE")),
                    }
                }
                _ => {
                    let s = string(x, &p)?;

                    if s == "NONE" {
                        disabled = true;
                    } else {
                        hc.command = s;
                    }
                }
            },
            "interval" => hc.interval_secs = duration_secs(x, &p)?,
            "timeout" => hc.timeout_secs = duration_secs(x, &p)?,
            "retries" => hc.retries = uint(x, &p)?,
            "start_period" => hc.start_period_secs = duration_secs(x, &p)?,
            "start_interval" => hc.start_interval_secs = duration_secs(x, &p)?,
            "disable" => disabled = boolean(x, &p)?,
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        }
    }

    if disabled {
        return Ok(None);
    }

    if hc.command.trim().is_empty() {
        return Err(err(&format!("{path}.test"), "required"));
    }

    Ok(Some(hc))
}

pub(crate) fn extra_hosts(v: &Value, path: &str) -> Res<Vec<String>> {
    let entries = match v {
        Value::Object(_) => pairs(v, path, '=')?,
        _ => strings(v, path)?
            .iter()
            .map(|s| {
                // `name:ip` (Compose) or `name=ip` (newer Compose).
                let (n, ip) = s
                    .split_once('=')
                    .or_else(|| s.split_once(':'))
                    .ok_or_else(|| err(path, format!("`{s}`: name:ip")))?;

                Ok((n.to_owned(), ip.to_owned()))
            })
            .collect::<Res<_>>()?,
    };

    Ok(entries.into_iter().map(|(n, ip)| format!("{n}:{ip}")).collect())
}

pub(crate) fn ulimits(v: &Value, path: &str) -> Res<Vec<Ulimit>> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping of ulimit names"))?;
    let num = |x: &Value, p: &str| x.as_i64().ok_or_else(|| err(p, "a whole number"));

    m.iter()
        .map(|(name, x)| {
            let p = format!("{path}.{name}");

            let (soft, hard) = match x {
                Value::Object(o) => {
                    for k in o.keys() {
                        if k != "soft" && k != "hard" {
                            return Err(err(&format!("{p}.{k}"), "soft or hard"));
                        }
                    }

                    let soft =
                        num(o.get("soft").ok_or_else(|| err(&format!("{p}.soft"), "required"))?, &format!("{p}.soft"))?;
                    let hard =
                        num(o.get("hard").ok_or_else(|| err(&format!("{p}.hard"), "required"))?, &format!("{p}.hard"))?;

                    (soft, hard)
                }
                _ => {
                    let n = num(x, &p)?;

                    (n, n)
                }
            };

            Ok(Ulimit { name: name.clone(), soft, hard })
        })
        .collect()
}

pub(crate) fn tmpfs(s: &str, path: &str) -> Res<Tmpfs> {
    let (target, opts) = s.split_once(':').unwrap_or((s, ""));
    let mut size_mb = 0;

    for o in opts.split(',').filter(|o| !o.is_empty()) {
        let size = o.strip_prefix("size=").ok_or_else(|| err(path, format!("`{o}`: only size= is supported")))?;
        size_mb = memory_mb(&Value::String(size.to_owned()), path)?;
    }

    Ok(Tmpfs { target: target.to_owned(), size_mb })
}

pub(crate) fn devices(v: &Value, path: &str) -> Res<Vec<Device>> {
    list(v, path)?
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let p = format!("{path}[{i}]");

            if let Some(m) = e.as_object() {
                let mut d = Device { host: String::new(), container: String::new(), permissions: String::new() };

                for (k, x) in m {
                    match k.as_str() {
                        "source" => d.host = string(x, &format!("{p}.source"))?,
                        "target" => d.container = string(x, &format!("{p}.target"))?,
                        "permissions" => d.permissions = string(x, &format!("{p}.permissions"))?,
                        _ => return Err(err(&format!("{p}.{k}"), "source, target or permissions")),
                    }
                }

                return Ok(d);
            }

            let s = string(e, &p)?;
            let mut parts = s.splitn(3, ':');
            let host = parts.next().unwrap_or_default().to_owned();
            let container = parts.next().unwrap_or_default().to_owned();
            let permissions = parts.next().unwrap_or_default().to_owned();

            Ok(Device { host, container, permissions })
        })
        .collect()
}

pub(crate) fn service_networks(v: &Value, path: &str, declared: &BTreeMap<String, String>) -> Res<Vec<String>> {
    let names: Vec<String> = match v {
        Value::Object(m) => {
            for (k, x) in m {
                if !x.is_null() && x.as_object().is_none_or(|o| !o.is_empty()) {
                    return Err(err(&format!("{path}.{k}"), "network options (aliases, addresses) are not supported"));
                }
            }

            m.keys().cloned().collect()
        }
        _ => strings(v, path)?,
    };

    let mut out = Vec::new();

    for n in names.iter().filter(|n| *n != "default") {
        let docker = declared
            .get(n)
            .ok_or_else(|| err(path, format!("`{n}` is not declared under the top-level networks (external: true)")))?;
        out.push(docker.clone());
    }

    Ok(out)
}
