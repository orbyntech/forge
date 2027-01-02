mod own;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use forge_catalog::AppSpec;
use forge_catalog::deploy::Program;
use forge_catalog::swarm::RegistryAuth;
use rustix::fs as rfs;
use serde_json::{Value, json};

use super::*;

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// Found on the lab: RustFS (uid 10001) crash-looped on a bind folder
/// Forge had made root-owned. Only numeric, non-root ids are applied.
#[test]
fn bind_folder_owner_comes_from_numeric_users() {
    assert_eq!(numeric_user("10001"), Some((10001, None)));
    assert_eq!(numeric_user("1654:1654"), Some((1654, Some(1654))));
    assert_eq!(numeric_user("app"), None);
    assert_eq!(numeric_user("0"), None);
    assert_eq!(numeric_user(""), None);
}

#[test]
fn container_options_map_onto_the_docker_create_body() {
    let spec: AppSpec = serde_json::from_value(json!({
        "environment": "uat", "name": "cache", "runtime": "container", "image": "redis:7",
        "cap_add": ["CAP_NET_ADMIN"], "cap_drop": ["ALL"],
        "ulimits": [{"name": "nofile", "soft": 1024, "hard": 4096}],
        "tmpfs": [{"target": "/tmp", "size_mb": 64}, {"target": "/run"}],
        "dns": ["192.0.2.53"], "sysctls": [["net.core.somaxconn", "1024"]],
        "devices": [{"host": "/dev/fuse"}], "init": true,
    }))
    .unwrap();
    let mut body = json!({ "HostConfig": {} });
    apply_runtime_options(&mut body, &spec);
    let h = &body["HostConfig"];

    assert_eq!(h["CapAdd"], json!(["NET_ADMIN"]));
    assert_eq!(h["CapDrop"], json!(["ALL"]));
    assert_eq!(h["Ulimits"], json!([{ "Name": "nofile", "Soft": 1024, "Hard": 4096 }]));
    assert_eq!(h["Tmpfs"], json!({ "/tmp": "size=64m", "/run": "" }));
    assert_eq!(h["Dns"], json!(["192.0.2.53"]));
    assert_eq!(h["Sysctls"], json!({ "net.core.somaxconn": "1024" }));
    assert_eq!(
        h["Devices"],
        json!([{ "PathOnHost": "/dev/fuse", "PathInContainer": "/dev/fuse", "CgroupPermissions": "rwm" }])
    );
    assert_eq!(h["Init"], json!(true));
}

#[test]
fn the_supervisor_follows_the_restart_policy() {
    let spec = |v: Value| -> AppSpec {
        let mut b = json!({ "environment": "uat", "name": "w", "runtime": "systemd", "command": "/usr/bin/true" });

        for (k, x) in v.as_object().unwrap() {
            b[k] = x.clone();
        }

        serde_json::from_value(b).unwrap()
    };

    let legacy = spec(json!({}));
    assert!(restart_again(&legacy, Some(0), 99), "the old flag restarts always");

    let on_failure = spec(json!({ "restart_policy": "on-failure", "restart_max_attempts": 2 }));
    assert!(!restart_again(&on_failure, Some(0), 0), "a clean exit is not restarted");
    assert!(restart_again(&on_failure, Some(1), 0));
    assert!(restart_again(&on_failure, None, 1), "a failed start counts as a failure");
    assert!(!restart_again(&on_failure, Some(1), 2), "the limit is reached");

    let unlimited = spec(json!({ "restart_policy": "on-failure" }));
    assert!(restart_again(&unlimited, Some(1), 10_000));
    assert!(!restart_again(&spec(json!({ "restart_policy": "no" })), Some(1), 0));
}

#[test]
fn secret_files_are_bound_read_only_at_their_targets() {
    let f = forge_catalog::secret_files::MountedFile {
        name: "app.conf".into(),
        target: "/etc/app/app.conf".into(),
        mode: 0o444,
        uid: 0,
        gid: 0,
        value: "x".into(),
    };
    let binds = file_binds("/var/lib/forge-agent/secrets/prod/api", &[f]);

    assert_eq!(binds, ["/var/lib/forge-agent/secrets/prod/api/app.conf:/etc/app/app.conf:ro"]);
}

#[test]
fn a_spec_without_options_adds_nothing() {
    let spec: AppSpec = serde_json::from_value(json!({
        "environment": "uat", "name": "web", "runtime": "container", "image": "nginx:1.27",
    }))
    .unwrap();
    let mut body = json!({ "HostConfig": {} });
    apply_runtime_options(&mut body, &spec);

    assert_eq!(body, json!({ "HostConfig": {} }));
    assert_eq!(spec.effective_restart().docker_name(), "unless-stopped");
}

#[test]
fn a_container_between_two_restarts_is_not_ready() {
    let state = |more: Value| {
        let mut s = json!({ "Status": "running", "Running": true, "Restarting": false, "ExitCode": 0,
                            "StartedAt": "2026-01-01T10:00:00.5Z" });
        s.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        container_state(&json!({ "State": s }))
    };

    let ready = state(json!({}));
    assert_eq!(ready.failing, None);
    assert_eq!(ready.program.unwrap().run(), Some("2026-01-01T10:00:00.5Z"));

    // Docker says `Running: true` here too.
    let looping = state(json!({ "Status": "restarting", "Restarting": true, "ExitCode": 3 }));
    assert!(looping.failing.as_deref().unwrap().contains("exit code 3"), "{looping:?}");
    assert_eq!(looping.program, Some(Program::Restarting { exit_code: 3 }));

    let ended = state(json!({ "Status": "exited", "Running": false }));
    assert_eq!(ended.failing.as_deref(), Some("the container is exited"));
    assert_eq!(ended.program, Some(Program::Ended { exit_code: 0 }));
    let sick = state(json!({ "Health": { "Status": "unhealthy" } }));
    assert_eq!(sick.failing.as_deref(), Some("the image HEALTHCHECK reports unhealthy"));
    assert!(state(json!({ "Health": { "Status": "healthy" } })).failing.is_none());
}

#[test]
fn a_unit_says_what_its_program_does() {
    let show = |active: &str, sub: &str, code: i64| {
        unit_program(&format!("ExecMainStatus={code}\nInvocationID=0af1\nActiveState={active}\nSubState={sub}\n"))
    };

    assert_eq!(show("active", "running", 0), Some(Program::Running { run: Some("0af1".into()) }));
    assert_eq!(show("activating", "start", 0), Some(Program::Running { run: Some("0af1".into()) }));
    assert_eq!(show("activating", "auto-restart", 7), Some(Program::Restarting { exit_code: 7 }));
    assert_eq!(show("failed", "failed", 0), Some(Program::Ended { exit_code: 1 }));
    assert_eq!(show("inactive", "dead", 0), Some(Program::Ended { exit_code: 0 }));
    assert_eq!(unit_program("Failed to connect to bus"), None);
}

#[test]
fn only_network_blips_are_pulled_again() {
    assert!(transient_pull_error(
        "Docker: Get \"https://registry-1.docker.io/v2/\": net/http: request canceled (Client.Timeout exceeded while awaiting headers) (HTTP 500)"
    ));
    assert!(transient_pull_error("read tcp 10.0.0.2:5000: connection reset by peer"));
    assert!(!transient_pull_error("pull access denied for nosuch/image, repository does not exist"));
    assert!(!transient_pull_error("manifest unknown"));
}

/// A fake Docker Engine that answers every request with `status` and
/// `body`, and records each request head.
fn fake_docker(
    dir: &Path,
    status: &'static str,
    body: &'static str,
) -> (std::path::PathBuf, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let path = dir.join("docker.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();

    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];

            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }

                buf.extend_from_slice(&chunk[..n]);
            }

            log.lock().unwrap().push(String::from_utf8_lossy(&buf).to_string());
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(reply.as_bytes()).await.unwrap();
        }
    });

    (path, seen)
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// A deploy from a private registry sends Docker's `X-Registry-Auth`
/// with the pull; a public image sends no such header.
#[tokio::test]
async fn a_pull_carries_the_registry_credential_only_when_given() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "200 OK", "{\"status\":\"Downloaded newer image\"}\n");
    let auth = RegistryAuth("eyJ1c2VybmFtZSI6ImJvdCJ9".into());

    pull(&socket, "ghcr.io/acme/app", "1", Some(&auth)).await.unwrap();
    pull(&socket, "nginx", "1.27", None).await.unwrap();

    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].contains("/images/create?fromImage=ghcr.io/acme/app&tag=1"), "{}", seen[0]);
    assert_eq!(header(&seen[0], "x-registry-auth"), Some("eyJ1c2VybmFtZSI6ImJvdCJ9"));
    assert!(seen[1].contains("/images/create?fromImage=nginx&tag=1.27"), "{}", seen[1]);
    assert_eq!(header(&seen[1], "x-registry-auth"), None, "a public image sends no credential");
}

/// An image named by digest that the node has is not asked for again; a tag
/// always is, because it can move.
#[tokio::test]
async fn an_image_the_node_has_by_digest_is_not_pulled_again() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "200 OK", "{}");
    let digest = format!("ghcr.io/acme/app@sha256:{}", "a".repeat(64));

    fetch(&socket, &digest, None).await.unwrap();
    let asked = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].starts_with(&format!("GET http://docker/v1.43/images/{digest}/json")), "{asked:?}");

    fetch(&socket, "ghcr.io/acme/app:1", None).await.unwrap();
    let asked = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].starts_with("POST http://docker/v1.43/images/create?"), "{asked:?}");

    // Not there: pulled by its digest.
    let empty = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(empty.path(), "404 Not Found", "{\"message\":\"no such image\"}");
    let missing = fetch(&socket, &digest, None).await.unwrap_err();
    assert!(matches!(&missing, super::error::AppsError::ImageNotFound { image } if *image == digest), "{missing}");
    let asked = seen.lock().unwrap().clone();
    assert!(
        asked[1].starts_with("POST http://docker/v1.43/images/create?fromImage=ghcr.io/acme/app&tag=sha256:"),
        "{asked:?}"
    );
}

/// `unauthorized` is not a network blip: the pull fails at once, and
/// the message names the registry host but never the credential.
#[tokio::test]
async fn a_refused_pull_fails_at_once_and_names_the_host() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) =
        fake_docker(dir.path(), "500 Internal Server Error", "{\"message\":\"error from registry: unauthorized\"}");
    let auth = RegistryAuth("c2VjcmV0LXRva2Vu".into());

    let e = pull(&socket, "ghcr.io/acme/app", "1", Some(&auth)).await.unwrap_err().to_string();
    assert_eq!(seen.lock().unwrap().len(), 1, "no retry");
    assert!(e.contains("ghcr.io") && e.contains("refused the credentials"), "{e}");
    assert!(e.contains("unauthorized"), "Docker's own words stay: {e}");
    assert!(!e.contains("c2VjcmV0LXRva2Vu"), "{e}");

    let e = pull(&socket, "ghcr.io/acme/app", "1", None).await.unwrap_err().to_string();
    assert!(e.contains("add a registry for ghcr.io"), "{e}");
}

#[test]
fn refusals_are_told_apart_from_blips() {
    assert!(refused_pull_error("Docker: error from registry: unauthorized (HTTP 500)"));
    assert!(refused_pull_error("Docker: pull access denied for acme/app (HTTP 404)"));
    assert!(refused_pull_error("Docker: Head \"https://ghcr.io/v2/a/b/manifests/1\": denied (HTTP 500)"));
    assert!(!refused_pull_error("Docker: manifest unknown (HTTP 404)"));
    assert!(!refused_pull_error("read tcp 10.0.0.2:5000: connection reset by peer"));
}

#[test]
fn passwd_lines_are_matched_by_name() {
    let line = "staging-api:x:998:997:Orbyn Forge app staging/api:/srv/forge/apps/staging/api:/usr/sbin/nologin\n";
    assert_eq!(
        parse_passwd("staging-api", line),
        Some(Account {
            uid: 998,
            gid: 997,
            gecos: "Orbyn Forge app staging/api".into(),
            home: "/srv/forge/apps/staging/api".into(),
            shell: "/usr/sbin/nologin".into(),
        })
    );
    assert_eq!(parse_passwd("staging", line), None, "a prefix is another account");
    assert_eq!(parse_passwd("x", "x:x:1"), None, "short line");
}

#[tokio::test]
async fn only_accounts_shaped_like_forge_ones_are_adopted() {
    let spec: AppSpec = serde_json::from_value(serde_json::json!({
        "environment": "staging", "name": "api", "runtime": "systemd", "command": "true"
    }))
    .unwrap();
    let good =
        Account { uid: 998, gid: 997, gecos: spec.user_mark(), home: spec.home(), shell: "/usr/sbin/nologin".into() };

    // The test home does not exist here, so ownership is not checked.
    assert!(shaped_like_app_account(&spec.home(), &good).await);
    let human = Account { home: "/home/alice".into(), shell: "/bin/bash".into(), uid: 1000, gid: 1000, ..good };
    assert!(!shaped_like_app_account(&spec.home(), &human).await, "a user who set the mark with chfn");
    let mut root = Account { uid: 0, gid: 0, ..human };
    root.home = spec.home();
    root.shell = "/usr/sbin/nologin".into();
    assert!(!shaped_like_app_account(&spec.home(), &root).await, "uid 0");
    let shell = Account { uid: 998, gid: 997, gecos: spec.user_mark(), home: spec.home(), shell: "/bin/bash".into() };
    assert!(!shaped_like_app_account(&spec.home(), &shell).await, "login shell");
}

#[test]
fn app_stores_of_different_apps_never_share_a_folder() {
    // Slugs contain `-`: `a-b`/`c` and `a`/`b-c` must not collide.
    assert_ne!(app_store("a-b", "c"), app_store("a", "b-c"));
    assert_eq!(app_store("staging", "api"), "/var/lib/forge-app-store/staging/api");
}

#[test]
fn a_nologin_shell_is_found() {
    assert!(Path::new(nologin_shell()).exists() || nologin_shell() == "/bin/false");
}

#[test]
fn launcher_folder_refuses_a_symlink_planted_by_the_app_user() {
    let home = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(target.path(), home.path().join(".forge")).unwrap();
    let h = home.path().to_str().unwrap();
    let err = open_forge_dir(h, true, me()).unwrap_err().to_string();
    assert!(err.contains("symlink"), "{err}");
    assert!(open_forge_dir(h, false, me()).is_err());

    // Nothing was written through the link.
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[test]
fn launcher_folder_refuses_a_folder_owned_by_someone_else() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".forge")).unwrap();
    let err = open_forge_dir(home.path().to_str().unwrap(), true, me().wrapping_add(1)).unwrap_err().to_string();
    assert!(err.contains("not owned by root"), "{err}");
}

#[test]
fn launcher_is_written_and_removed_without_following_links() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path().to_str().unwrap();
    assert!(open_forge_dir(h, false, me()).unwrap().is_none());
    let dir = open_forge_dir(h, true, me()).unwrap().unwrap();

    // A planted `run.sh.tmp` link and a `bin` with a link to a victim file.
    let victim = home.path().join("victim");
    std::fs::write(&victim, "keep").unwrap();
    std::os::unix::fs::symlink(&victim, home.path().join(".forge/run.sh.tmp")).unwrap();
    std::fs::create_dir(home.path().join(".forge/bin")).unwrap();
    std::os::unix::fs::symlink(&victim, home.path().join(".forge/bin/php")).unwrap();
    write_at(&dir, "run.sh", "#!/bin/sh\nexec true\n", 0o755).unwrap();
    remove_bin_at(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    let run = home.path().join(".forge/run.sh");
    assert_eq!(std::fs::read_to_string(&run).unwrap(), "#!/bin/sh\nexec true\n");
    assert_eq!(std::fs::metadata(&run).unwrap().permissions().mode() & 0o777, 0o755);
    assert!(!home.path().join(".forge/bin").exists());

    // A `bin` made the way write_launcher makes it is removed again.
    rfs::mkdirat(&dir, "bin", rfs::Mode::from_raw_mode(0o755)).unwrap();
    let bin = rfs::openat(&dir, "bin", dir_open_flags(), rfs::Mode::empty()).unwrap();
    rfs::symlinkat("/usr/bin/php8.3", &bin, "php").unwrap();
    remove_bin_at(&dir).unwrap();
    assert!(!home.path().join(".forge/bin").exists());
    drop(dir);

    // Removing the launcher through a planted link does nothing to the target.
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("run.sh"), "x").unwrap();
    std::fs::remove_file(&run).unwrap();
    std::fs::remove_dir(home.path().join(".forge")).unwrap();
    std::os::unix::fs::symlink(other.path(), home.path().join(".forge")).unwrap();
    assert!(open_forge_dir(h, false, me()).is_err());
    assert!(other.path().join("run.sh").exists());
}

#[test]
fn app_states_carry_labels_state_and_exit_code() {
    let list = json!([
        {"Id": "c2", "State": "exited", "Status": "Exited (137) 2 minutes ago",
         "Labels": {"forge.app": "prod/web", "forge.slot": "b", "forge.release": "4"}},
        {"Id": "c1", "State": "running", "Status": "Up 3 hours", "Labels": {"forge.app": "prod/api"}},
        {"Id": "c3", "State": "exited", "Status": "Exited (0)", "Names": ["/shop-web-1"], "Labels": {}},
    ]);
    let rows = group_app_states(&list);

    assert_eq!(rows.as_array().map(Vec::len), Some(3));
    assert_eq!(rows[0]["app"], "");
    assert_eq!(rows[0]["name"], "shop-web-1");
    assert_eq!(rows[0]["state"], "exited");
    assert_eq!(rows[1]["app"], "prod/api");
    assert_eq!(rows[1]["exit_code"], Value::Null);
    assert_eq!(rows[2]["release"], "4");
    assert_eq!(rows[2]["exit_code"], 137);
}

/// The texts the control plane shows for a refused pull and for a folder or
/// file the helper cannot make.
#[test]
fn pull_and_file_messages_are_pinned() {
    assert_eq!(
        refused_pull("ghcr.io/acme/app", "1", true, "Docker: denied (HTTP 500)").to_string(),
        "the registry ghcr.io refused the credentials Forge has for it while pulling ghcr.io/acme/app:1; check the registry for ghcr.io in Forge (Settings > Registries): its user name, and a token that may read this image (Docker: denied (HTTP 500))"
    );
    assert_eq!(
        refused_pull("ghcr.io/acme/app", "1", false, "Docker: denied (HTTP 500)").to_string(),
        "the registry ghcr.io refused to pull ghcr.io/acme/app:1 without credentials (or the image does not exist); for a private image add a registry for ghcr.io in Forge (Settings > Registries, or forge registries add) and deploy again (Docker: denied (HTTP 500))"
    );

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    std::fs::write(&file, "x").unwrap();
    let below = format!("{}/sub", file.display());
    let not_dir = std::io::Error::from_raw_os_error(rustix::io::Errno::NOTDIR.raw_os_error());

    assert_eq!(mkdir(&below, 0o700).unwrap_err().to_string(), format!("{below}: {not_dir}"));
    assert_eq!(write(&format!("{below}/x"), "y", 0o600).unwrap_err().to_string(), format!("{below}: {not_dir}"));
}

/// The runner's refusals and failures as the control plane sees them (kind
/// and text): commands, folders, the launcher folder, actions and specs.
#[tokio::test]
async fn runner_errors_are_pinned() {
    use crate::error::seen;

    let gone = std::io::Error::from_raw_os_error(2);
    let e = sh("/nonexistent/forge-x", &["a"]).await.unwrap_err();
    assert_eq!(seen(e), ("IoAt", format!("/nonexistent/forge-x: {gone}")));
    let e = sh("sh", &["-c", "echo boom >&2; exit 3"]).await.unwrap_err();
    assert_eq!(seen(e), ("Tool", "sh -c echo boom >&2; exit 3: boom".to_owned()));

    // Folders and files below a plain file.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    std::fs::write(&file, "x").unwrap();
    let below = format!("{}/sub", file.display());
    let not_dir = std::io::Error::from_raw_os_error(rustix::io::Errno::NOTDIR.raw_os_error());
    assert_eq!(seen(mkdir(&below, 0o700).unwrap_err()), ("IoAt", format!("{below}: {not_dir}")));
    assert_eq!(seen(write(&format!("{below}/x"), "y", 0o600).unwrap_err()), ("IoAt", format!("{below}: {not_dir}")));

    // The launcher folder: a link, a folder of someone else, no home.
    let home = tempfile::tempdir().unwrap();
    let h = home.path().to_str().unwrap();
    std::os::unix::fs::symlink(dir.path(), home.path().join(".forge")).unwrap();
    let e = open_forge_dir(h, true, me()).unwrap_err();
    assert_eq!(seen(e), ("Denied", format!("{h}/.forge is a symlink or not a directory; remove it and deploy again")));
    let other = tempfile::tempdir().unwrap();
    let o = other.path().to_str().unwrap();
    std::fs::create_dir(other.path().join(".forge")).unwrap();
    let e = open_forge_dir(o, true, me().wrapping_add(1)).unwrap_err();
    assert_eq!(seen(e), ("Denied", format!("{o}/.forge is not owned by root; remove it and deploy again")));
    let missing = format!("{h}/missing");
    let e = open_forge_dir(&missing, false, me()).unwrap_err();
    assert_eq!(seen(e), ("Failed", format!("{missing}: {}", rustix::io::Errno::NOENT)));

    // Unzipped trees that cannot lose a top folder.
    let empty = tempfile::tempdir().unwrap();
    let one = "stripComponents needs one top folder in the zip".to_owned();
    assert_eq!(
        seen(strip_zip("nobody", "/", empty.path().to_str().unwrap(), 1).await.unwrap_err()),
        ("Invalid", one.clone())
    );
    assert_eq!(seen(strip_zip("nobody", "/", dir.path().to_str().unwrap(), 1).await.unwrap_err()), ("Invalid", one));
    let e = strip_zip("nobody", "/", &format!("{h}/missing"), 1).await.unwrap_err();
    assert_eq!(seen(e), ("Io", gone.to_string()));

    // Actions and specs.
    let container_spec: AppSpec = serde_json::from_value(json!({
        "environment": "uat", "name": "cache", "runtime": "container", "image": "redis:7"
    }))
    .unwrap();
    let native_spec: AppSpec = serde_json::from_value(json!({
        "environment": "uat", "name": "api", "runtime": "systemd", "command": "true"
    }))
    .unwrap();
    let unknown = "unknown action `bogus`".to_owned();
    assert_eq!(seen(container("bogus", &container_spec, 10, None).await.unwrap_err()), ("Invalid", unknown.clone()));
    assert_eq!(seen(native("bogus", &native_spec, 10).await.unwrap_err()), ("Invalid", unknown));
    let image = forge_catalog::deploy::ArtifactRef::Image { image: "redis:7".into(), digest: None };
    let e = stage(&native_spec, "nobody", &image).await.unwrap_err();
    assert_eq!(seen(e), ("Invalid", "an image is not fetched into a folder".to_owned()));
    let bad_image = forge_catalog::deploy::ArtifactRef::Image { image: "Not An Image".into(), digest: None };
    let e = stage(&native_spec, "nobody", &bad_image).await.unwrap_err();
    assert_eq!(seen(e), ("Invalid", "not an image reference".to_owned()));

    let mut bad = native_spec.clone();
    bad.name = "Not Valid".into();
    let why = bad.validate().unwrap_err();
    assert_eq!(seen(run("status", &bad, 10, None).await.unwrap_err()), ("Invalid", why.clone()));
    assert_eq!(seen(follow(&bad, "", &|_| {}).await.unwrap_err()), ("Invalid", why));

    let e = app_account("zz-forge-none", "nope").await.unwrap_err();
    assert_eq!(
        seen(e),
        ("NotFound", "zz-forge-none/nope has no account on this node yet; deploy the app first".to_owned())
    );

    // The supervisor's spec file: missing, then not JSON.
    let spec_file = format!("{}/spec.json", dir.path().display());
    assert_eq!(seen(supervise(&spec_file).await.unwrap_err()), ("Io", gone.to_string()));
    std::fs::write(&spec_file, "x").unwrap();
    let bad_json = serde_json::from_str::<AppSpec>("x").unwrap_err().to_string();
    assert_eq!(seen(supervise(&spec_file).await.unwrap_err()), ("Json", bad_json));

    // A refused pull is a denial.
    assert_eq!(seen(refused_pull("nginx", "1", false, "x")).0, "Denied");
}

/// Found on the lab: a deploy whose start failed (host port 5341 taken)
/// left its container in `Created`. A failed start now removes the
/// container it just created; a deploy that starts removes nothing.
#[tokio::test]
async fn a_failed_start_removes_the_container_it_created() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "204 No Content", "");
    let t = std::time::Duration::from_secs(5);
    let refused =
        crate::docker::docker_error(500, br#"{"message":"listen tcp4 0.0.0.0:8080: bind: address already in use"}"#);

    let e = discard_on_failure(&socket, "forge-app-ops-seq", t, async { Err(super::error::AppsError::Agent(refused)) })
        .await
        .unwrap_err();
    assert!(e.to_string().contains("address already in use"), "the start's own error is returned: {e}");

    let seen_now = seen.lock().unwrap().clone();
    assert_eq!(seen_now.len(), 1, "{seen_now:?}");
    assert!(
        seen_now[0].starts_with("DELETE http://docker/v1.43/containers/forge-app-ops-seq?force=1 "),
        "{}",
        seen_now[0]
    );

    discard_on_failure(&socket, "forge-app-ops-seq", t, async { Ok(()) }).await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1, "a started container stays");
}

/// Removing a container that is already gone (a retried step) is fine.
#[tokio::test]
async fn discarding_a_container_that_is_gone_is_fine() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "404 Not Found", r#"{"message":"No such container"}"#);

    discard_created(&socket, "forge-app-ops-seq", std::time::Duration::from_secs(5)).await;
    assert_eq!(seen.lock().unwrap().len(), 1);
}

/// A start refused because a host port is taken names the service's ports.
#[test]
fn a_taken_host_port_is_named() {
    let spec: AppSpec = serde_json::from_value(json!({
        "environment": "ops", "name": "seq", "runtime": "container", "image": "datalust/seq:2024", "ports": ["8080:80"]
    }))
    .unwrap();
    let taken = crate::docker::docker_error(
        500,
        br#"{"message":"driver failed programming external connectivity: Bind for 0.0.0.0:8080 failed: port is already allocated"}"#,
    );
    let e = start_error(&spec, taken).to_string();
    assert!(e.starts_with("a host port this service publishes (8080:80) is already in use"), "{e}");

    let other = crate::docker::docker_error(500, br#"{"message":"OCI runtime create failed"}"#);
    assert_eq!(start_error(&spec, other).to_string(), "Docker: OCI runtime create failed (HTTP 500)");
}

/// A deploy of a spec that publishes a reserved host port (saved before
/// the server refused it) fails before anything is pulled or created.
#[tokio::test]
async fn a_deploy_on_a_reserved_host_port_is_refused_first() {
    let spec: AppSpec = serde_json::from_value(json!({
        "environment": "ops", "name": "seq", "runtime": "container", "image": "datalust/seq:2024", "ports": ["5341:80"]
    }))
    .unwrap();

    let e = run("deploy", &spec, 0, None).await.unwrap_err().to_string();
    assert!(e.contains("host port 5341/tcp is reserved"), "{e}");
}

/// Docker drops a start interval sent with an API version older than 1.44,
/// and refuses that version when the engine is older.
#[tokio::test]
async fn a_start_interval_is_sent_so_that_docker_keeps_it() {
    let body = json!({ "Healthcheck": { "StartInterval": 1 } });
    let plain = json!({ "Healthcheck": { "StartInterval": 0 } });
    let t = std::time::Duration::from_secs(5);

    for (engine, sent) in [(r#"{"ApiVersion":"1.51"}"#, "v1.44"), (r#"{"ApiVersion":"1.43"}"#, "v1.43")] {
        let dir = tempfile::tempdir().unwrap();
        let (socket, seen) = fake_docker(dir.path(), "200 OK", engine);

        crate::docker::call_at(&socket, "POST", "/containers/create", Some(&body), t).await.unwrap();
        crate::docker::call_at(&socket, "POST", "/containers/create", Some(&plain), t).await.unwrap();

        let seen = seen.lock().unwrap().clone();
        assert!(seen[1].starts_with(&format!("POST http://docker/{sent}/containers/create ")), "{seen:?}");
        assert!(seen[2].starts_with("POST http://docker/v1.43/containers/create "), "{seen:?}");
    }
}
