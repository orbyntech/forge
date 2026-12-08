//! Validating a request against the catalog and building the recipe environment.

use std::collections::BTreeMap;

use crate::{ACTIONS, BUILD_PARAM, Package, Param, ParamKind, find, versions};

/// A request that passed validation: what the helper will run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validated {
    pub package: &'static Package,
    pub version: &'static str,
    pub action: &'static str,
    /// Environment for the recipe (`FORGE_PKG_*`, `FORGE_P_*`).
    pub env: BTreeMap<String, String>,
}

fn valid_ident_list(v: &str) -> bool {
    v.len() <= 512
        && v.split(',').all(|s| {
            !s.is_empty()
                && s.len() <= 32
                && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        })
}

fn valid_address(v: &str) -> bool {
    v.is_empty()
        || (v.len() <= 253
            && !v.starts_with(['-', '.'])
            && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':')))
}

impl Param {
    pub(crate) fn check(&self, v: &str) -> Result<(), String> {
        let ok = match self.kind {
            ParamKind::Port => v.parse::<u16>().is_ok_and(|n| n > 0),
            ParamKind::Choice { options } => options.contains(&v),
            ParamKind::Bool => matches!(v, "true" | "false"),
            ParamKind::List => valid_ident_list(v),
            ParamKind::Address => valid_address(v),
        };

        if !ok {
            return Err(format!("invalid value for `{}`", self.key));
        }

        if self.must_accept && v != "true" {
            return Err(format!("`{}` must be accepted", self.label));
        }

        Ok(())
    }
}

/// Validates a request against the catalog. Unknown packages, versions,
/// actions and parameters are rejected; missing parameters take defaults.
pub fn validate(
    package: &str,
    version: &str,
    action: &str,
    params: &BTreeMap<String, String>,
) -> Result<Validated, String> {
    let pkg = find(package).ok_or_else(|| format!("unknown package `{package}`"))?;
    let version = *pkg
        .versions
        .iter()
        .find(|v| **v == version)
        .ok_or_else(|| format!("{} has no version `{version}`", pkg.name))?;
    let action = *ACTIONS.iter().find(|a| **a == action).ok_or_else(|| format!("unknown action `{action}`"))?;
    let build = params.get(BUILD_PARAM);
    if let Some(b) = build {
        if !matches!(action, "install" | "upgrade") {
            return Err(format!("`{BUILD_PARAM}` only applies to install and upgrade"));
        }

        if !versions::valid_build(b) {
            return Err(format!("invalid build `{b}`"));
        }
    }

    if let Some(k) =
        params.keys().find(|k| k.as_str() != BUILD_PARAM && !pkg.params.iter().any(|p| p.key == k.as_str()))
    {
        return Err(format!("{} has no parameter `{k}`", pkg.name));
    }

    let mut env = BTreeMap::new();
    env.insert("FORGE_PKG_ID".to_owned(), pkg.id.to_owned());
    env.insert("FORGE_PKG_VERSION".to_owned(), version.to_owned());

    if let Some(b) = build {
        env.insert("FORGE_PKG_BUILD".to_owned(), b.clone());
    }

    for p in pkg.params {
        let v = params.get(p.key).map_or(p.default, String::as_str);

        // Lifecycle actions other than install reuse what was installed;
        // licence acceptance only gates installation.
        if action == "install" || !p.must_accept {
            p.check(v)?;
        }

        env.insert(format!("FORGE_P_{}", p.key.to_ascii_uppercase()), v.to_owned());
    }

    Ok(Validated { package: pkg, version, action, env })
}

/// Environment for the Windows runner: the validated variables plus the
/// package's winget ids and the action. `None` if the package has no
/// Windows install.
#[must_use]
pub fn winget_env(v: &Validated) -> Option<BTreeMap<String, String>> {
    if v.package.winget.is_empty() {
        return None;
    }

    let mut env = v.env.clone();
    env.insert("FORGE_WINGET".to_owned(), v.package.winget.to_owned());
    env.insert("FORGE_WINGET_SERVICE".to_owned(), v.package.winget_service.to_owned());
    env.insert("FORGE_ACTION".to_owned(), v.action.to_owned());

    Some(env)
}
