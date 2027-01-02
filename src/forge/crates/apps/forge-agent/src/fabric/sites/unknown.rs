//! Keeping the node's answer to unknown names, and the profile's settings,
//! in step with its sites.

use std::path::Path;

use forge_catalog::SiteSpec;
use forge_catalog::ingress::{
    CATCH_ALL_CONF, NginxSettings, PROFILE_SETTINGS, catch_all, default_elsewhere, other_sites, rejects_handshakes,
    with_profile,
};
use forge_catalog::sites::{CUSTOM_DIR, SITES_DIR, Tls};

use super::nginx::{dump, nginx_bin, run, swap};
use crate::fabric::error::{FabricError, FabricResult};

/// A file and its new content; `None` removes it.
pub(crate) type Change = (String, Option<String>);

/// The settings of the cluster profile applied on this node, if any.
fn profile() -> FabricResult<Option<NginxSettings>> {
    match std::fs::read(PROFILE_SETTINGS) {
        Ok(text) => serde_json::from_slice(&text)
            .map(Some)
            .map_err(|e| FabricError::file(PROFILE_SETTINGS, std::io::Error::new(std::io::ErrorKind::InvalidData, e))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(FabricError::file(PROFILE_SETTINGS, e)),
    }
}

/// The site's main configuration as this node serves it.
pub(super) fn rendered(spec: &SiteSpec, with_tls: bool) -> FabricResult<String> {
    Ok(with_profile(&spec.render(with_tls), &spec.custom, profile()?.as_ref()))
}

/// The sites in `sites` with the settings of `profile`, or without any.
/// Only files that change are returned.
fn repainted(sites: &Path, custom: &Path, profile: Option<&NginxSettings>) -> FabricResult<Vec<Change>> {
    let entries = match std::fs::read_dir(sites) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(FabricError::file(sites.display().to_string(), e)),
    };

    let mut out = Vec::new();

    for entry in entries {
        let path = entry.map_err(|e| FabricError::file(sites.display().to_string(), e))?.path();
        let name = path.file_name().map(std::ffi::OsStr::to_os_string).unwrap_or_default();

        if path.extension().is_none_or(|x| x != "conf") || path == Path::new(CATCH_ALL_CONF) {
            continue;
        }

        let shown = path.display().to_string();
        let now = std::fs::read_to_string(&path).map_err(|e| FabricError::file(shown.clone(), e))?;

        let own = match std::fs::read_to_string(custom.join(&name)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(FabricError::file(custom.join(&name).display().to_string(), e)),
        };

        let next = with_profile(&now, &own, profile);

        if next != now {
            out.push((shown, Some(next)));
        }
    }

    out.sort();

    Ok(out)
}

/// The changes that give every site of this node the settings of `profile`.
pub(crate) fn sites_with(profile: Option<&NginxSettings>) -> FabricResult<Vec<Change>> {
    repainted(Path::new(SITES_DIR), Path::new(CUSTOM_DIR), profile)
}

/// The change that takes the refusing blocks away before `spec` is applied or
/// removed, when both cannot be there: the site answers unknown names itself,
/// or the blocks use its certificate. [`refuse_unknown`] writes them again.
pub(super) fn make_room(spec: &SiteSpec, removing: bool) -> Option<Change> {
    let now = std::fs::read_to_string(CATCH_ALL_CONF).ok()?;
    let in_the_way = (spec.default_site && !removing) || now.contains(&spec.cert_files().0);

    in_the_way.then(|| (CATCH_ALL_CONF.to_owned(), None))
}

/// Refuses `spec` when it shall answer unknown names and a site of this node
/// already does. `nginx -t` would refuse it too, without naming that site.
pub(super) async fn check_default(spec: &SiteSpec) -> FabricResult<()> {
    if !spec.default_site {
        return Ok(());
    }

    // What cannot be read here is for `nginx -t` to judge.
    let Ok(text) = dump(nginx_bin()?).await else { return Ok(()) };
    let https = (spec.tls != Tls::Off).then_some(spec.https_port);
    let ports: Vec<u16> = std::iter::once(spec.http_port).chain(https).collect();

    match default_elsewhere(&text, &spec.site_path(), &ports) {
        Ok(Some(file)) => Err(FabricError::DefaultTaken { file }),
        Ok(None) | Err(_) => Ok(()),
    }
}

/// Brings the blocks that refuse unknown names up to date after a change of
/// the sites. Returns a warning instead of failing: the sites work. When Forge
/// cannot tell who answers unknown names, blocks already there stay.
pub(crate) async fn refuse_unknown() -> Option<String> {
    let update = async {
        let nginx = nginx_bin()?;
        let version = run(nginx, &["-v"]).await?;
        let wanted = catch_all(&dump(nginx).await?, rejects_handshakes(&version))
            .map_err(|e| FabricError::Rejected(e.to_string()))?;

        let now = match std::fs::read_to_string(CATCH_ALL_CONF) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(FabricError::file(CATCH_ALL_CONF, e)),
        };

        if wanted != now {
            swap(&[(CATCH_ALL_CONF.to_owned(), wanted)]).await?;
        }

        Ok::<(), FabricError>(())
    };

    update.await.err().map(|e| format!("names no endpoint serves are not refused on this node: {e}"))
}

/// The sites on this node that are not Forge's; empty when nobody knows.
pub(crate) async fn sites_of_others() -> Vec<String> {
    let Ok(nginx) = nginx_bin() else { return Vec::new() };

    match dump(nginx).await {
        Ok(text) => other_sites(&text),
        Err(e) => {
            tracing::warn!(error = %e, "could not read the Nginx configuration of this node");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_forges_own_sites_get_the_settings_and_can_lose_them() {
        let tmp = tempfile::tempdir().unwrap();
        let (sites, custom) = (tmp.path().join("sites"), tmp.path().join("custom"));
        assert!(repainted(&sites, &custom, None).unwrap().is_empty(), "a node without sites");
        std::fs::create_dir_all(&sites).unwrap();
        std::fs::create_dir_all(&custom).unwrap();
        let block = "server {\n    listen 80;\n    server_name a.example.com;\n}\n";
        std::fs::write(sites.join("a.conf"), block).unwrap();
        std::fs::write(sites.join("a.conf.bak"), block).unwrap();
        std::fs::write(custom.join("a.conf"), "keepalive_timeout 3s;\n").unwrap();

        let settings = NginxSettings::default();
        let with = repainted(&sites, &custom, Some(&settings)).unwrap();
        assert_eq!(with.len(), 1);
        let text = with[0].1.clone().unwrap();
        assert!(text.contains("server_tokens off;") && !text.contains("keepalive_timeout"), "{text}");

        std::fs::write(sites.join("a.conf"), text).unwrap();
        assert!(repainted(&sites, &custom, Some(&settings)).unwrap().is_empty(), "nothing left to change");
        assert_eq!(repainted(&sites, &custom, None).unwrap()[0].1.as_deref(), Some(block));
    }
}
