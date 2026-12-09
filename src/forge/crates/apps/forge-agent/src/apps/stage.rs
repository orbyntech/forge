//! Staging release archives and pruning old releases.

use std::path::Path;

use forge_catalog::AppSpec;

use super::*;
use crate::error::{AgentError, AgentResult};

/// Most bytes a release archive may have (2 GiB).
pub(crate) const MAX_ARCHIVE: u64 = 2 * 1024 * 1024 * 1024;
/// Release folders kept per app (older ones are removed when a new one is staged).
pub(crate) const KEEP_RELEASES: u64 = 5;

/// Runs `args` as the app's own account, with its home as `HOME`.
pub(crate) async fn as_app(user: &str, home: &str, args: &[&str]) -> AgentResult<String> {
    let mut full = vec!["-u", user, "--", "env", "GIT_TERMINAL_PROMPT=0"];
    let home_env = format!("HOME={home}");
    full.push(&home_env);
    full.extend_from_slice(args);

    sh("runuser", &full).await
}

/// Fetches a release's code into `<home>/releases/<n>` (#73), once: a
/// pinned Git commit, or an archive checked against its SHA-256. Download
/// and unpacking run as the app's own account, so a hostile archive can
/// only touch what that account can write anyway; root only checks the
/// result (without following links) and renames it into place.
pub(crate) async fn stage(spec: &AppSpec, user: &str, a: &forge_catalog::deploy::ArtifactRef) -> AgentResult<()> {
    use forge_catalog::deploy::{ArchiveKind, ArtifactRef};
    a.validate().map_err(AgentError::Invalid)?;
    let home = spec.home();
    let releases = format!("{home}/releases");
    let dir = spec.release_dir();
    let marker = format!("{dir}/.forge-release");

    let want = match a {
        ArtifactRef::Git { commit, .. } => format!("git {commit}"),
        ArtifactRef::Archive { sha256, .. } => format!("sha256 {sha256}"),
        ArtifactRef::Image { .. } => return Err(AgentError::invalid("an image is not fetched into a folder")),
    };

    if crate::updates::self_update::read_nofollow(Path::new(&marker), 4096)
        .is_some_and(|m| String::from_utf8_lossy(&m).trim() == want)
    {
        return Ok(());
    }

    as_app(user, &home, &["mkdir", "-p", &releases]).await?;
    let tmp = format!("{releases}/.staging-{}", spec.release);
    let _ = as_app(user, &home, &["rm", "-rf", &tmp]).await;

    match a {
        ArtifactRef::Git { repo, commit, .. } => {
            as_app(user, &home, &["git", "init", "-q", &tmp]).await?;
            as_app(user, &home, &["git", "-C", &tmp, "fetch", "-q", "--depth", "1", repo, commit]).await.map_err(
                |e| {
                    AgentError::tool(format!(
                        "git fetch {commit} failed (is git installed and the commit reachable?): {e}"
                    ))
                },
            )?;
            as_app(
                user,
                &home,
                &["git", "-C", &tmp, "-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD"],
            )
            .await?;
            let head = as_app(user, &home, &["git", "-C", &tmp, "rev-parse", "HEAD"]).await?;
            if head.trim() != commit {
                return Err(AgentError::tool(format!("checked out {} instead of {commit}", head.trim())));
            }
        }
        ArtifactRef::Archive { url, sha256, strip_components } => {
            let file = format!("{releases}/.download-{}", spec.release);

            // A retried step starts from a fresh download.
            let _ = as_app(user, &home, &["rm", "-f", &file]).await;

            // curl streams to disk as the app's account. `prlimit --fsize`
            // stops it at the cap even when the server sends no
            // Content-Length (`--max-filesize` alone cannot).
            let max = MAX_ARCHIVE.to_string();
            let fsize = format!("--fsize={max}:{max}");
            as_app(
                user,
                &home,
                &[
                    "prlimit",
                    &fsize,
                    "curl",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--max-redirs",
                    "5",
                    "--max-time",
                    "1800",
                    "--max-filesize",
                    &max,
                    "-o",
                    &file,
                    url,
                ],
            )
            .await
            .map_err(|e| AgentError::failed(format!("download failed (archives are limited to 2 GiB): {e}")))?;

            // Hashed in 64 KiB chunks off the async runtime: memory stays
            // flat whatever the archive's size.
            let path = std::path::PathBuf::from(&file);
            let hashed =
                tokio::task::spawn_blocking(move || crate::updates::self_update::sha256_nofollow(&path, MAX_ARCHIVE))
                    .await
                    .map_err(|e| AgentError::failed(format!("hashing the archive stopped: {e}")))?;

            let got = match hashed {
                Ok((got, _)) => got,
                Err(e) => {
                    let _ = tokio::fs::remove_file(&file).await;
                    return Err(AgentError::failed(format!("cannot read the downloaded archive: {e}")));
                }
            };

            if got != *sha256 {
                let _ = tokio::fs::remove_file(&file).await;
                return Err(AgentError::denied(format!("the archive's SHA-256 is {got}, not {sha256}: refused")));
            }

            as_app(user, &home, &["mkdir", "-p", &tmp]).await?;
            let strip = format!("--strip-components={strip_components}");

            let r = match ArchiveKind::of(url) {
                Some(ArchiveKind::TarGz) => {
                    as_app(
                        user,
                        &home,
                        &["tar", "-xzf", &file, "-C", &tmp, "--no-same-owner", "--no-same-permissions", &strip],
                    )
                    .await
                }
                Some(ArchiveKind::Tar) => {
                    as_app(
                        user,
                        &home,
                        &["tar", "-xf", &file, "-C", &tmp, "--no-same-owner", "--no-same-permissions", &strip],
                    )
                    .await
                }
                Some(ArchiveKind::Zip) => {
                    let r = as_app(user, &home, &["unzip", "-q", &file, "-d", &tmp])
                        .await
                        .map_err(|e| AgentError::tool(format!("unzip failed (is unzip installed?): {e}")));

                    if r.is_ok() && *strip_components > 0 {
                        strip_zip(user, &home, &tmp, *strip_components).await?;
                    }

                    r
                }
                None => Err(AgentError::failed("unknown archive type")),
            };

            let _ = tokio::fs::remove_file(&file).await;
            r?;
        }
        ArtifactRef::Image { .. } => {}
    }

    as_app(user, &home, &["sh", "-c", "printf '%s\\n' \"$1\" > \"$2\"", "sh", &want, &format!("{tmp}/.forge-release")])
        .await?;
    let _ = as_app(user, &home, &["rm", "-rf", &dir]).await;
    as_app(user, &home, &["mv", &tmp, &dir]).await?;
    prune_releases(user, &home, &releases, spec.release.parse().unwrap_or(0)).await;

    Ok(())
}

/// Drops `n` leading folders of an unzipped tree (each level must be one folder).
pub(crate) async fn strip_zip(user: &str, home: &str, tmp: &str, n: u32) -> AgentResult<()> {
    for _ in 0..n {
        let entries: Vec<_> = std::fs::read_dir(tmp).map_err(AgentError::from)?.filter_map(Result::ok).collect();

        let [only] = entries.as_slice() else {
            return Err(AgentError::invalid("stripComponents needs one top folder in the zip"));
        };

        if !only.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            return Err(AgentError::invalid("stripComponents needs one top folder in the zip"));
        }

        let inner = only.path().to_string_lossy().into_owned();
        let up = format!("{tmp}.up");
        as_app(user, home, &["mv", &inner, &up]).await?;
        as_app(user, home, &["rmdir", tmp]).await?;
        as_app(user, home, &["mv", &up, tmp]).await?;
    }

    Ok(())
}

/// Removes release folders older than the newest [`KEEP_RELEASES`] (as the app).
pub(crate) async fn prune_releases(user: &str, home: &str, releases: &str, current: u64) {
    let Ok(rd) = std::fs::read_dir(releases) else { return };

    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Ok(n) = name.parse::<u64>()
            && n + KEEP_RELEASES <= current
        {
            let _ = as_app(user, home, &["rm", "-rf", &format!("{releases}/{name}")]).await;
        }
    }
}
