//! The app's own system account and its app store (D-081).

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use forge_catalog::AppSpec;

use super::error::{AppsError, AppsResult};
use super::*;
use crate::error::AgentResult;

//
// Every native app runs as its own system account, named after it
// (`<ns>-<app>`, see `AppSpec::user_candidates`) and marked as Forge's in its
// GECOS comment. Forge adopts an existing account only with exactly that
// mark, so it never takes over a system or human account. Only portable
// tools are used (`getent`, `useradd`, `usermod`, `groupmod`): Debian,
// Ubuntu and RHEL-likes alike.

/// One account from the system's user database (NSS, so LDAP users count).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Account {
    pub(crate) uid: u32,
    pub(crate) gid: u32,
    pub(crate) gecos: String,
    pub(crate) home: String,
    pub(crate) shell: String,
}

/// Parses one `getent passwd` line for `name`.
pub(crate) fn parse_passwd(name: &str, line: &str) -> Option<Account> {
    let f: Vec<&str> = line.trim_end().split(':').collect();
    if f.len() < 7 || f[0] != name {
        return None;
    }

    Some(Account {
        uid: f[2].parse().ok()?,
        gid: f[3].parse().ok()?,
        gecos: f[4].to_owned(),
        home: f[5].to_owned(),
        shell: f[6].to_owned(),
    })
}

/// Primary groups that grant root-equivalent rights.
pub(crate) const PRIVILEGED_GROUPS: [&str; 6] = ["root", "sudo", "wheel", "adm", "admin", "docker"];

/// Whether `a` looks like an account Forge made for this app, apart from
/// the mark: not root, a login-refusing shell, its home exactly the app's
/// folder (a user can change their own comment with `chfn` on some
/// systems, never their home), the home owned by it when it exists, and a
/// primary group without root-equivalent rights.
pub(crate) async fn shaped_like_app_account(home: &str, a: &Account) -> bool {
    if a.uid == 0 || a.gid == 0 || a.home != home {
        return false;
    }

    if !(a.shell.ends_with("/nologin") || a.shell == "/bin/false") {
        return false;
    }

    if let Ok(meta) = std::fs::symlink_metadata(&a.home) {
        use std::os::unix::fs::MetadataExt;

        if !meta.is_dir() || meta.uid() != a.uid {
            return false;
        }
    }

    let group = sh("getent", &["group", &a.gid.to_string()]).await.unwrap_or_default();
    let group = group.split(':').next().unwrap_or("").trim();

    !PRIVILEGED_GROUPS.contains(&group)
}

pub(crate) async fn account(name: &str) -> Option<Account> {
    let out = sh("getent", &["passwd", name]).await.ok()?;
    parse_passwd(name, out.lines().next()?)
}

/// The login shell that refuses logins: its path differs between distros.
pub(crate) fn nologin_shell() -> &'static str {
    ["/usr/sbin/nologin", "/sbin/nologin", "/usr/bin/nologin"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .unwrap_or("/bin/false")
}

/// An app's account if it exists: the candidate name that carries Forge's
/// mark for this app and has the shape Forge gives it. Two such accounts
/// mean someone imitated one: refused.
pub(crate) async fn find_account(environment: &str, app: &str) -> AppsResult<Option<(String, Account)>> {
    let mark = forge_catalog::apps::app_user_mark(environment, app);
    let home = forge_catalog::apps::app_home(environment, app);
    let mut found = Vec::new();

    for name in forge_catalog::apps::app_user_candidates(environment, app) {
        if let Some(a) = account(&name).await
            && a.gecos == mark
            && shaped_like_app_account(&home, &a).await
        {
            found.push((name, a));
        }
    }

    match found.len() {
        0 => Ok(None),
        1 => Ok(found.pop()),
        _ => Err(AppsError::AccountClaimed {
            environment: environment.to_owned(),
            app: app.to_owned(),
            accounts: found.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "),
        }),
    }
}

pub(crate) async fn find_user(spec: &AppSpec) -> AppsResult<Option<String>> {
    Ok(find_account(&spec.environment, &spec.name).await?.map(|(n, _)| n))
}

/// The account a native app runs as on this node, for running file
/// operations on its folder as it (D-083): name, uid and gid. Never taken
/// from a request; resolved here from the environment and app name.
pub async fn app_account(environment: &str, app: &str) -> AgentResult<(String, u32, u32)> {
    Ok(account_of(environment, app).await?)
}

/// [`app_account`] with the feature's error.
async fn account_of(environment: &str, app: &str) -> AppsResult<(String, u32, u32)> {
    use std::os::unix::fs::MetadataExt;

    let Some((name, a)) = find_account(environment, app).await? else {
        return Err(AppsError::NoAccount { environment: environment.to_owned(), app: app.to_owned() });
    };

    // Fail closed: the folder must exist as a real directory of that account.
    match std::fs::symlink_metadata(&a.home) {
        Ok(m) if m.is_dir() && m.uid() == a.uid => Ok((name, a.uid, a.gid)),
        _ => Err(AppsError::HomeMissing { home: a.home, name }),
    }
}

/// Where an app's trash and revisions live (D-083): outside its folder,
/// which apps often serve as files, in root-owned parents it cannot rename.
/// `<ns>/<app>`, not `<ns>-<app>`: slugs contain `-`, so `a-b`/`c` and
/// `a`/`b-c` would share a folder.
#[must_use]
pub fn app_store(environment: &str, app: &str) -> String {
    format!("{APP_STORES}/{environment}/{app}")
}

pub(crate) const APP_STORES: &str = "/var/lib/forge-app-store";

/// Creates the app's store (0700, owned by the app) under root-owned,
/// traversable parents. An existing one must be a real folder owned by it.
pub fn ensure_app_store(environment: &str, app: &str, uid: u32, gid: u32) -> AgentResult<String> {
    Ok(make_app_store(environment, app, uid, gid)?)
}

/// [`ensure_app_store`] with the feature's error.
pub(crate) fn make_app_store(environment: &str, app: &str, uid: u32, gid: u32) -> AppsResult<String> {
    use std::os::unix::fs::MetadataExt;
    mkdir(APP_STORES, 0o711)?;
    mkdir(&format!("{APP_STORES}/{environment}"), 0o711)?;
    let dir = app_store(environment, app);
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && m.uid() == uid => return Ok(dir),
        Ok(_) => return Err(AppsError::StoreNotOwn { dir }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => return Err(AppsError::File { path: dir, source }),
    }

    std::fs::create_dir(&dir).map_err(|source| AppsError::File { path: dir.clone(), source })?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
        .map_err(|source| AppsError::File { path: dir.clone(), source })?;

    // Just created by root in a root-owned parent: no link can stand in its place.
    std::os::unix::fs::lchown(&dir, Some(uid), Some(gid))
        .map_err(|source| AppsError::File { path: dir.clone(), source })?;

    Ok(dir)
}

/// Renames the account an older Forge created (`fa-<app>-<hash>`) to the
/// readable name. The uid stays, so every file the app owns stays its own.
pub(crate) async fn rename_legacy(spec: &AppSpec, legacy: &str, new: &str) -> AppsResult<()> {
    // `usermod -l` refuses while the account runs processes.
    if has_systemd() {
        let unit = spec.unit();
        let _ = sh("systemctl", &["stop", &format!("{unit}.service")]).await;
    } else {
        stop_supervisor(spec).await;
    }

    sh("usermod", &["--login", new, "--comment", &spec.user_mark(), legacy]).await?;

    if sh("getent", &["group", legacy]).await.is_ok() {
        sh("groupmod", &["--new-name", new, legacy]).await?;
    }

    tracing::info!(app = %spec.key(), from = legacy, to = new, "app account renamed");

    Ok(())
}

/// Creates, adopts or renames the app's account and prepares its home.
/// Returns the account name.
pub(crate) async fn ensure_user(spec: &AppSpec) -> AppsResult<String> {
    let user = match find_user(spec).await? {
        Some(u) => u,
        None => {
            let mut free = None;

            for name in spec.user_candidates() {
                if account(&name).await.is_none() {
                    free = Some(name);
                    break;
                }
            }

            let Some(name) = free else {
                return Err(AppsError::NamesTaken { app: spec.key(), names: spec.user_candidates().join(", ") });
            };

            let legacy = spec.legacy_user();
            match account(&legacy).await {
                Some(a) if shaped_like_app_account(&spec.home(), &a).await => {
                    rename_legacy(spec, &legacy, &name).await?;
                }
                _ => {
                    sh(
                        "useradd",
                        &[
                            "--system",
                            "--user-group",
                            "--home-dir",
                            &spec.home(),
                            "--shell",
                            nologin_shell(),
                            "--comment",
                            &spec.user_mark(),
                            &name,
                        ],
                    )
                    .await?;
                }
            }

            name
        }
    };

    // World-traversable parents; the app directory itself is private to the app user.
    for dir in ["/srv/forge", "/srv/forge/apps", &format!("/srv/forge/apps/{}", spec.environment)] {
        mkdir(dir, 0o755)?;
    }

    mkdir(&spec.home(), 0o750)?;
    sh("chown", &[&format!("{user}:{user}"), &spec.home()]).await?;

    // Traversable, not listable.
    mkdir(&format!("/etc/forge/apps/{}", spec.environment), 0o711)?;

    // Trash and revisions of the file explorer on this app's folder (D-083).
    if let Some(a) = account(&user).await {
        make_app_store(&spec.environment, &spec.name, a.uid, a.gid)?;
    }

    Ok(user)
}

/// Removes the app's store if it is a real folder owned by the app's
/// account (`remove_dir_all` does not follow links).
pub(crate) async fn remove_app_store(spec: &AppSpec) {
    use std::os::unix::fs::MetadataExt;
    let dir = app_store(&spec.environment, &spec.name);
    let Ok(Some((_, a))) = find_account(&spec.environment, &spec.name).await else { return };
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && m.uid() == a.uid) {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The env file of a native app: root and the app's own group may read it.
pub(crate) async fn write_app_env(spec: &AppSpec, user: &str) -> AppsResult<()> {
    write(&spec.env_path(), &spec.env_file(), 0o600)?;
    sh("chown", &[&format!("root:{user}"), &spec.env_path()]).await?;

    std::fs::set_permissions(spec.env_path(), std::fs::Permissions::from_mode(0o640)).map_err(AppsError::from)
}
