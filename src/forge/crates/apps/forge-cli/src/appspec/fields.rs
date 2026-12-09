//! Single definition fields from flags: the console link, secret file references and tmpfs mounts.

use serde_json::{Map, Value, json};

use super::AppFlags;
use crate::error::{CliError, Result};

/// Applies `--console-port`, `--console-path` and `--console-scheme` to
/// the definition's console link (`console`).
pub(super) fn apply_console(b: &mut Map<String, Value>, f: &AppFlags) -> Result<()> {
    use forge_catalog::console_link::SPEC_KEY;

    if f.console_port == Some(0) {
        if f.console_path.is_some() || f.console_scheme.is_some() {
            return Err(CliError::usage(
                "--console-port 0 removes the console link; drop --console-path and --console-scheme",
            ));
        }

        b.remove(SPEC_KEY);

        return Ok(());
    }

    if f.console_port.is_none() && f.console_path.is_none() && f.console_scheme.is_none() {
        return Ok(());
    }

    let mut link = b.get(SPEC_KEY).filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));

    if let Some(p) = f.console_port {
        link["port"] = json!(p);
    }

    if let Some(p) = &f.console_path {
        link["path"] = json!(p);
    }

    if let Some(s) = f.console_scheme {
        link["scheme"] = json!(s.as_str());
    }

    let parsed: forge_catalog::console_link::ConsoleLink = serde_json::from_value(link.clone()).map_err(|_| {
        CliError::usage("--console-path and --console-scheme need --console-port (the service has no console link)")
    })?;
    parsed.validate().map_err(CliError::usage)?;
    b.insert(SPEC_KEY.into(), link);

    Ok(())
}

/// `ITEM[:TARGET]` of `--secret` or `--config` as a secret file reference.
/// The last `:` separates the target, so an item name with a `:` needs a
/// target.
pub(super) fn parse_file_ref(spec: &str, kind: forge_catalog::secret_files::FileKind) -> Result<Value> {
    let (item, target) = match spec.rsplit_once(':') {
        Some((i, t)) if !t.is_empty() => (i, Some(t)),
        _ => (spec, None),
    };

    let item = item.trim();

    if item.is_empty() {
        return Err(CliError::usage(format!("--{} {spec}: name a credential vault item", flag_of(kind))));
    }

    let r = forge_catalog::secret_files::FileRef {
        kind,
        item: item.to_owned(),
        target: forge_catalog::secret_files::FileRef::target_for(kind, item, target),
        mode: None,
        uid: None,
        gid: None,
    };
    r.validate().map_err(|m| CliError::usage(format!("--{} {spec}: {m}", flag_of(kind))))?;

    serde_json::to_value(&r).map_err(|e| CliError::usage(e.to_string()))
}

pub(super) const fn flag_of(kind: forge_catalog::secret_files::FileKind) -> &'static str {
    match kind {
        forge_catalog::secret_files::FileKind::Secret => "secret",
        forge_catalog::secret_files::FileKind::Config => "config",
    }
}

/// `PATH[:SIZE_MB]` of `--tmpfs`.
pub(super) fn parse_tmpfs(spec: &str) -> Result<Value> {
    let (target, size) = match spec.split_once(':') {
        Some((t, s)) => {
            let mb: u32 =
                s.parse().map_err(|_| CliError::usage(format!("--tmpfs {spec}: SIZE_MB must be a number")))?;
            (t, mb)
        }
        None => (spec, 0),
    };

    Ok(json!({ "target": target, "size_mb": size }))
}
