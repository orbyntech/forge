//! Parsing a compose file: keys, top-level objects and file modes.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::secret_files::{FileKind, FileRef};

use super::*;

pub(crate) const TOP_KEYS: &[&str] = &["services", "name", "version", "volumes", "networks", "secrets", "configs"];

pub(crate) const SERVICE_KEYS: &[&str] = &[
    "image",
    "command",
    "entrypoint",
    "working_dir",
    "environment",
    "ports",
    "volumes",
    "healthcheck",
    "user",
    "hostname",
    "labels",
    "extra_hosts",
    "cap_add",
    "cap_drop",
    "ulimits",
    "tmpfs",
    "dns",
    "sysctls",
    "devices",
    "init",
    "read_only",
    "stop_grace_period",
    "networks",
    "restart",
    "deploy",
    "depends_on",
    "secrets",
    "configs",
    "x-forge",
];

/// Service keys refused with a reason of their own.
pub(crate) fn refused_service_key(key: &str, v: &Value) -> Option<&'static str> {
    Some(match key {
        "build" => "Forge runs images: build and push the image, then set `image`",
        "privileged" => "privileged containers are not allowed; add the capabilities it needs with cap_add",
        "network_mode" if v.as_str() == Some("host") => "host networking is not allowed; publish ports instead",
        "network_mode" => "not supported: services join the cluster container network",
        "env_file" => {
            "the server never reads files: `forge services apply` inlines env_file; elsewhere list the variables under environment"
        }
        "container_name" => "Forge names containers itself",
        "links" | "external_links" => "services reach each other by name through the cluster DNS",
        "pid" | "ipc" | "userns_mode" | "cgroup_parent" | "uts" => "host namespaces are not allowed",
        _ => return None,
    })
}

/// Reads a services file (already parsed from YAML).
pub fn parse(tree: &Value) -> Res<ServicesFile> {
    let top = tree.as_object().ok_or_else(|| err("", "a services file is a mapping with `services:`"))?;

    for (k, _) in top {
        if !TOP_KEYS.contains(&k.as_str()) && !k.starts_with("x-") {
            return Err(err(k, "unknown key; see the services file reference"));
        }
    }

    let name = match top.get("name") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let n = string(v, "name")?;

            if !crate::apps::valid_slug(&n, 40) {
                return Err(err("name", "lowercase letters, digits and dashes (max 40)"));
            }

            Some(n)
        }
    };

    check_volumes(top.get("volumes"))?;
    let declared = Declared {
        networks: top_networks(top.get("networks"))?,
        secrets: top_objects(top.get("secrets"), FileKind::Secret)?,
        configs: top_objects(top.get("configs"), FileKind::Config)?,
    };
    let services = top
        .get("services")
        .and_then(Value::as_object)
        .ok_or_else(|| err("services", "required: a mapping of services"))?;

    if services.is_empty() {
        return Err(err("services", "lists no service"));
    }

    if services.len() > MAX_SERVICES {
        return Err(err("services", format!("at most {MAX_SERVICES} services")));
    }

    let mut parsed = Vec::with_capacity(services.len());

    for (n, v) in services {
        parsed.push(service(n, v, &declared)?);
    }

    let services = dependency_order(parsed)?;

    Ok(ServicesFile { name, services })
}

/// Top-level `volumes:` declares named volumes; Forge creates them on the
/// node on first use, so only `external: true` (or nothing) is accepted.
pub(crate) fn check_volumes(v: Option<&Value>) -> Res<()> {
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(()) };
    let m = v.as_object().ok_or_else(|| err("volumes", "a mapping of volume names"))?;

    for (name, def) in m {
        let path = format!("volumes.{name}");

        if !crate::swarm_service::volume_name_ok(name) {
            return Err(err(&path, "invalid volume name"));
        }

        match def {
            Value::Null => {}
            Value::Object(d) => {
                for (k, x) in d {
                    if k != "external" {
                        return Err(err(&format!("{path}.{k}"), "not supported: volumes use the node's local driver"));
                    }

                    boolean(x, &format!("{path}.{k}"))?;
                }
            }
            _ => return Err(err(&path, "a mapping or empty")),
        }
    }

    Ok(())
}

/// Top-level `networks:`: existing Docker networks (`external: true`),
/// optionally under another `name`. Returns compose name → Docker name.
pub(crate) fn top_networks(v: Option<&Value>) -> Res<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(out) };
    let m = v.as_object().ok_or_else(|| err("networks", "a mapping of network names"))?;

    for (name, def) in m {
        let path = format!("networks.{name}");
        let d =
            def.as_object().ok_or_else(|| err(&path, "set external: true (Forge connects to existing networks)"))?;
        let mut docker = name.clone();
        let mut external = false;

        for (k, x) in d {
            match k.as_str() {
                "external" => external = boolean(x, &format!("{path}.external"))?,
                "name" => docker = string(x, &format!("{path}.name"))?,
                _ => {
                    return Err(err(
                        &format!("{path}.{k}"),
                        "not supported: Forge connects to existing networks; services share the cluster container network",
                    ));
                }
            }
        }

        if !external {
            return Err(err(&format!("{path}.external"), "must be true: Forge connects to existing networks"));
        }

        out.insert(name.clone(), docker);
    }

    Ok(out)
}

/// What the top level declares: compose name → Docker network, and
/// compose name → credential vault item for secrets and configs.
pub(crate) struct Declared {
    pub(crate) networks: BTreeMap<String, String>,
    pub(crate) secrets: BTreeMap<String, String>,
    pub(crate) configs: BTreeMap<String, String>,
}

impl Declared {
    pub(crate) fn objects(&self, kind: FileKind) -> &BTreeMap<String, String> {
        match kind {
            FileKind::Secret => &self.secrets,
            FileKind::Config => &self.configs,
        }
    }
}

/// Top-level `secrets:` or `configs:`: each `external: true`, naming a
/// credential vault item (its own key unless `name` says otherwise), as on
/// the Swarm path (D-171). `file:`, `environment:` and `content:` are
/// refused: the server never reads files and values never sit in a file.
pub(crate) fn top_objects(v: Option<&Value>, kind: FileKind) -> Res<BTreeMap<String, String>> {
    let section = kind.section();
    let mut out = BTreeMap::new();
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(out) };
    let m = v.as_object().ok_or_else(|| err(section, "a mapping of names"))?;

    for (key, def) in m {
        let path = format!("{section}.{key}");

        if !object_key_ok(key) {
            return Err(err(&path, "names use letters, digits, `.`, `_` and `-`"));
        }

        let d = def.as_object().ok_or_else(|| err(&path, "set external: true and name the vault item"))?;
        let mut item = key.clone();
        let mut external = false;

        for (k, x) in d {
            match k.as_str() {
                "external" => external = boolean(x, &format!("{path}.external"))?,
                "name" => item = string(x, &format!("{path}.name"))?,
                "file" | "environment" | "content" => return Err(err(&format!("{path}.{k}"), FILE_REFUSED)),
                _ => return Err(err(&format!("{path}.{k}"), "not supported: only `external` and `name`")),
            }
        }

        if !external {
            return Err(err(&format!("{path}.external"), "must be true: the value lives in the credential vault"));
        }

        out.insert(key.clone(), item);
    }

    Ok(out)
}

pub(crate) fn object_key_ok(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// A service's `secrets:` or `configs:` list: short (`- name`) or long
/// syntax (`source`, `target`, `mode`, `uid`, `gid`).
pub(crate) fn service_objects(v: &Value, path: &str, kind: FileKind, declared: &Declared) -> Res<Vec<FileRef>> {
    let mut out = Vec::new();

    for (i, e) in list(v, path)?.iter().enumerate() {
        let at = format!("{path}[{i}]");
        let mut target = None;
        let mut mode = None;
        let mut uid = None;
        let mut gid = None;

        let source = match e {
            Value::String(s) => s.clone(),
            Value::Object(m) => {
                let mut source = None;

                for (k, x) in m {
                    let p = format!("{at}.{k}");

                    match k.as_str() {
                        "source" => source = Some(string(x, &p)?),
                        "target" => target = Some(string(x, &p)?),
                        "mode" => mode = Some(file_mode(x, &p)?),
                        "uid" => uid = Some(uint(x, &p)?),
                        "gid" => gid = Some(uint(x, &p)?),
                        _ => return Err(err(&p, "unknown key; use source, target, mode, uid or gid")),
                    }
                }

                source.ok_or_else(|| err(&format!("{at}.source"), "required"))?
            }
            _ => return Err(err(&at, "a name or a mapping with `source`")),
        };

        let item = declared.objects(kind).get(&source).ok_or_else(|| {
            err(&at, format!("`{source}` is not declared under the top-level {} (external: true)", kind.section()))
        })?;

        let r = FileRef {
            kind,
            item: item.clone(),
            target: FileRef::target_for(kind, &source, target.as_deref()),
            mode,
            uid,
            gid,
        };
        r.validate().map_err(|m| err(&at, m))?;
        out.push(r);
    }

    Ok(out)
}

/// A file mode: octal text (`"0440"`, which is how a leading zero reads)
/// or a number (YAML `0o440`).
pub(crate) fn file_mode(v: &Value, path: &str) -> Res<u32> {
    let n = match v {
        Value::String(s) => u32::from_str_radix(s.trim().trim_start_matches("0o"), 8).ok(),
        _ => v.as_u64().and_then(|n| u32::try_from(n).ok()),
    };

    n.filter(|n| *n <= 0o777).ok_or_else(|| err(path, "octal permission bits, for example `0440`"))
}
