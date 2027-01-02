use std::path::{Path, PathBuf};

use forge_proto::messages::RefusalCode;

use crate::executor::CommandError;
use crate::updates::error::UpdatesResult;

use super::*;

mod dns;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Files written for other users (the pin file) are 0644 whatever
/// the umask; the installer runs with a strict one.
#[cfg(unix)]
#[test]
fn written_files_are_world_readable() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("pins.toml");
    write_nofollow(&p, b"x")?;
    assert_eq!(std::fs::metadata(&p)?.permissions().mode() & 0o777, 0o644);

    Ok(())
}

#[test]
fn streamed_sha256_matches_the_one_shot_digest() -> TestResult {
    let dir = tempfile::tempdir()?;

    for len in [0usize, 1, 64 * 1024 - 1, 64 * 1024, 64 * 1024 + 1, 3 * 64 * 1024 + 17] {
        let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let p = dir.path().join(format!("f{len}"));
        std::fs::write(&p, &data)?;
        let want = hex::encode(ring::digest::digest(&ring::digest::SHA256, &data));
        assert_eq!(sha256_nofollow(&p, u64::MAX)?, (want, len as u64), "length {len}");
    }

    Ok(())
}

#[test]
fn streamed_sha256_handles_a_large_sparse_file_and_enforces_the_cap() -> TestResult {
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("sparse");
    let len = 300 * 1024 * 1024;
    std::fs::File::create(&p)?.set_len(len)?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let zeros = vec![0u8; 1024 * 1024];

    for _ in 0..300 {
        ctx.update(&zeros);
    }

    assert_eq!(sha256_nofollow(&p, len)?, (hex::encode(ctx.finish()), len));
    let err = sha256_nofollow(&p, len - 1).err().map(|e| e.kind());
    assert_eq!(err, Some(std::io::ErrorKind::FileTooLarge));

    Ok(())
}

#[cfg(unix)]
#[test]
fn streamed_sha256_does_not_follow_a_link() -> TestResult {
    let dir = tempfile::tempdir()?;
    let target = dir.path().join("t");
    std::fs::write(&target, b"x")?;
    let link = dir.path().join("l");
    std::os::unix::fs::symlink(&target, &link)?;
    assert!(sha256_nofollow(&link, u64::MAX).is_err());

    Ok(())
}

fn spec() -> UpdateSpec {
    UpdateSpec {
        version: "0.2.0".into(),
        download_base: "https://forge.example.com".into(),
        arch: "x86_64".into(),
        agent_sha256: "a".repeat(64),
        helper_sha256: "b".repeat(64),
        allow_downgrade: false,
        dns_sha256: None,
    }
}

#[test]
fn the_capability_names_every_blocker_and_warns_about_image_layers() {
    use forge_proto::facts::{Supervisor, UpdateIssue};
    let good = HostProbe {
        systemd: true,
        curl: true,
        bin_dir_writable: true,
        free_bytes: Some(1 << 30),
        binaries_bytes: 60 << 20,
        image_layer: false,
    };
    let c = assess(&good);
    assert!(c.ready && c.reasons.is_empty() && c.warnings.is_empty(), "{c:?}");
    assert_eq!(c.supervisor, Supervisor::Systemd);
    let bad = HostProbe {
        systemd: false,
        curl: false,
        bin_dir_writable: false,
        free_bytes: Some(100 << 20),
        binaries_bytes: 60 << 20,
        image_layer: true,
    };
    let c = assess(&bad);
    assert!(!c.ready);
    assert_eq!(c.supervisor, Supervisor::None);
    assert_eq!(
        c.reasons,
        [UpdateIssue::NoSystemd, UpdateIssue::NoCurl, UpdateIssue::BinDirNotWritable, UpdateIssue::LowDisk]
    );
    assert_eq!(c.warnings, [UpdateIssue::EphemeralContainer]);

    // Unknown free space is not a blocker.
    assert!(assess(&HostProbe { free_bytes: None, ..good }).ready);
}

#[test]
fn specs_are_validated() {
    assert!(validate(&spec()).is_ok());
    assert!(validate(&UpdateSpec { agent_sha256: "zz".into(), ..spec() }).is_err());
    assert!(validate(&UpdateSpec { dns_sha256: Some("zz".into()), ..spec() }).is_err());
    assert!(validate(&UpdateSpec { dns_sha256: Some("c".repeat(64)), ..spec() }).is_ok());
    assert!(validate(&UpdateSpec { arch: "mips".into(), ..spec() }).is_err());
    assert!(validate(&UpdateSpec { version: "1.0; rm -rf /".into(), ..spec() }).is_err());
    assert!(validate(&UpdateSpec { download_base: "file:///etc".into(), ..spec() }).is_err());
    assert!(validate(&UpdateSpec { download_base: "https://x/?a=b".into(), ..spec() }).is_err());
}

fn dirs() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let agent = tempfile::tempdir().unwrap_or_else(|_| std::process::abort());
    let root = tempfile::tempdir().unwrap_or_else(|_| std::process::abort());
    let state = root.path().join("forge-agent-helper");

    (agent, root, state)
}

/// A layout in temporary folders: `bin/` for the binaries.
fn layout(agent: &Path, root: &Path, state: &Path) -> Layout {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).ok();

    Layout {
        agent_bin: bin.join("forge-agent"),
        helper_bin: bin.join("forge-agent-helper"),
        dns_bin: bin.join("forge-dns"),
        state: state.to_path_buf(),
        agent_dir: agent.to_path_buf(),
    }
}

fn pending() -> Pending {
    Pending {
        from: "0.0.1".into(),
        to: crate::VERSION.into(),
        started_ms: now_ms(),
        helper_starts: 0,
        agent_restarts_base: None,
    }
}

#[test]
fn an_agent_crash_loop_is_counted_from_the_update() {
    let (agent, _root, state) = dirs();

    // No marker: never a crash loop.
    assert!(!agent_crash_loop_in(agent.path(), &state, 9));
    ensure_private_dir(&state).ok();

    // The unit had 7 restarts before the update; its restart resets the counter.
    save_pending(&Pending { agent_restarts_base: Some(7), ..pending() }, agent.path(), &state).ok();
    assert!(!agent_crash_loop_in(agent.path(), &state, 0));
    assert_eq!(read_marker(&state.join(PENDING)).and_then(|p| p.agent_restarts_base), Some(0));
    assert!(!agent_crash_loop_in(agent.path(), &state, MAX_STARTS - 1));
    assert!(agent_crash_loop_in(agent.path(), &state, MAX_STARTS));

    // A marker without a base (older helper) starts counting at the first reading.
    save_pending(&pending(), agent.path(), &state).ok();
    assert!(!agent_crash_loop_in(agent.path(), &state, 5));
    assert!(!agent_crash_loop_in(agent.path(), &state, 5 + MAX_STARTS - 1));
    assert!(agent_crash_loop_in(agent.path(), &state, 5 + MAX_STARTS));
}

#[test]
fn confirm_and_watchdog_use_the_marker() {
    let (agent, _root, state) = dirs();

    // No marker: nothing to do.
    let (l, host) = (layout(agent.path(), _root.path(), &state), FakeHost::default());
    assert_eq!(confirm_in(&l).unwrap_or_default()["confirmed"], false);
    assert!(watchdog_start_in(&l, &host).is_none());

    // A marker for this very version confirms; the agent sees its copy.
    ensure_private_dir(&state).ok();
    save_pending(&pending(), agent.path(), &state).ok();
    assert!(marker(agent.path()).exists());
    let wait = watchdog_start_in(&l, &host);
    assert!(wait.is_some_and(|w| w <= CONFIRM_WITHIN));
    assert_eq!(read_marker(&state.join(PENDING)).map(|p| p.helper_starts), Some(1));
    assert_eq!(confirm_in(&l).unwrap_or_default()["confirmed"], true);
    assert!(!marker(agent.path()).exists());
    assert!(!state.join(PENDING).exists());
}

#[test]
fn a_marker_left_by_an_older_helper_is_adopted() {
    let (agent, root, state) = dirs();
    let l = layout(agent.path(), root.path(), &state);
    std::fs::write(marker(agent.path()), serde_json::to_vec(&pending()).unwrap_or_default()).ok();
    assert!(watchdog_start_in(&l, &FakeHost::default()).is_some());
    assert!(state.join(PENDING).exists());
    assert_eq!(confirm_in(&l).unwrap_or_default()["confirmed"], true);
}

#[cfg(unix)]
#[test]
fn markers_never_follow_a_link_planted_by_the_agent_user() {
    let (agent, root, state) = dirs();

    // The agent user points its marker (and the temp name) at a root file.
    let victim = root.path().join("victim");
    std::fs::write(&victim, "keep").ok();
    std::os::unix::fs::symlink(&victim, marker(agent.path())).ok();
    std::os::unix::fs::symlink(&victim, marker(agent.path()).with_extension("json.tmp")).ok();
    ensure_private_dir(&state).ok();
    save_pending(&pending(), agent.path(), &state).ok();
    assert_eq!(std::fs::read_to_string(&victim).unwrap_or_default(), "keep");
    assert!(std::fs::symlink_metadata(marker(agent.path())).is_ok_and(|m| m.is_file()));

    // A link as the agent's marker is not read through.
    let _ = std::fs::remove_file(marker(agent.path()));
    let _ = std::fs::remove_file(state.join(PENDING));
    std::fs::write(&victim, serde_json::to_vec(&pending()).unwrap_or_default()).ok();
    std::os::unix::fs::symlink(&victim, marker(agent.path())).ok();
    assert!(read_marker(&marker(agent.path())).is_none());
}

#[cfg(unix)]
#[test]
fn the_helper_state_folder_must_be_a_real_private_directory() {
    use std::os::unix::fs::PermissionsExt;
    let (_agent, root, state) = dirs();
    let elsewhere = root.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).ok();
    std::os::unix::fs::symlink(&elsewhere, &state).ok();
    assert!(ensure_private_dir(&state).is_err());
    let _ = std::fs::remove_file(&state);
    ensure_private_dir(&state).unwrap_or_else(|e| panic!("{e}"));
    let mode = std::fs::metadata(&state).map(|m| m.permissions().mode() & 0o777).unwrap_or_default();
    assert_eq!(mode, 0o700);
}

// ------------------------------------------------------------ swap

/// The node, faked: downloads come from `files` by binary name, `--version`
/// prints from `versions` by binary name, restarts are counted.
#[derive(Debug, Default)]
struct FakeHost {
    files: std::collections::HashMap<&'static str, Vec<u8>>,
    versions: std::collections::HashMap<&'static str, String>,
    unsupervised: bool,
    downloads: std::sync::atomic::AtomicUsize,
    restarts: std::sync::atomic::AtomicUsize,
    dns_restarts: std::sync::atomic::AtomicUsize,
}

impl UpdateHost for FakeHost {
    fn supervised(&self) -> bool {
        !self.unsupervised
    }
    fn download(&self, url: &str, to: &Path) -> UpdatesResult<()> {
        self.downloads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let name = url.rsplit('/').next().unwrap_or_default();
        let body = self.files.get(name).ok_or_else(|| crate::error::AgentError::failed(format!("404 {url}")))?;

        Ok(std::fs::write(to, body)?)
    }
    fn report_version(&self, bin: &Path) -> UpdatesResult<String> {
        let name = bin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.versions
            .get(name.as_str())
            .cloned()
            .ok_or_else(|| crate::error::AgentError::failed(format!("{name} crashed")).into())
    }
    fn restart(&self) -> UpdatesResult<()> {
        self.restarts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
    fn restart_dns(&self) {
        self.dns_restarts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn agent_restarts(&self) -> Option<u32> {
        Some(0)
    }
}

const NEW: &str = "99.0.0";

fn sha(b: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, b))
}

/// A node with the old binaries installed, and a host offering new ones.
fn node() -> (tempfile::TempDir, tempfile::TempDir, Layout, FakeHost, UpdateSpec) {
    let (agent, root, state) = dirs();
    let l = layout(agent.path(), root.path(), &state);
    std::fs::write(&l.agent_bin, b"old agent").ok();
    std::fs::write(&l.helper_bin, b"old helper").ok();
    let host = FakeHost {
        files: [("forge-agent", b"new agent".to_vec()), ("forge-agent-helper", b"new helper".to_vec())].into(),
        versions: [
            ("forge-agent", format!("forge-agent {NEW}\n")),
            ("forge-agent-helper", format!("forge-agent-helper {NEW}\n")),
        ]
        .into(),
        ..FakeHost::default()
    };
    let u = UpdateSpec {
        version: NEW.into(),
        agent_sha256: sha(b"new agent"),
        helper_sha256: sha(b"new helper"),
        ..spec()
    };

    (agent, root, l, host, u)
}

fn installed(l: &Layout) -> (String, String) {
    let r = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    (r(&l.agent_bin), r(&l.helper_bin))
}

fn leftovers(l: &Layout) -> Vec<String> {
    let mut out = Vec::new();

    for dir in [l.agent_bin.parent().unwrap_or(Path::new("/")), l.state.as_path()] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.ends_with(".new") || n.starts_with("update-staging") || n == INTENT {
                out.push(n);
            }
        }
    }

    out
}

#[test]
fn an_update_swaps_both_binaries_keeps_prev_and_restarts() -> TestResult {
    let (_a, _r, l, host, u) = node();
    let out = apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert_eq!(out["updated"], true);
    assert_eq!(installed(&l), ("new agent".into(), "new helper".into()));
    assert_eq!(std::fs::read_to_string(prev(&l.agent_bin))?, "old agent");
    assert_eq!(std::fs::read_to_string(prev(&l.helper_bin))?, "old helper");
    assert_eq!(read_marker(&l.state.join(PENDING)).map(|p| p.to), Some(NEW.to_owned()));
    assert!(marker(&l.agent_dir).exists());
    assert!(leftovers(&l).is_empty(), "{:?}", leftovers(&l));
    assert_eq!(host.restarts.load(std::sync::atomic::Ordering::SeqCst), 1);

    Ok(())
}

#[test]
fn a_checksum_mismatch_installs_nothing() {
    let (_a, _r, l, host, u) = node();
    let e = apply_in(&UpdateSpec { helper_sha256: "c".repeat(64), ..u }, &l, &host).err();
    assert!(e.is_some_and(|e| e.message.contains("checksum mismatch")));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
    assert!(leftovers(&l).is_empty() && !l.state.join(PENDING).exists());
    assert_eq!(host.restarts.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn a_helper_that_fails_its_dry_run_installs_nothing() {
    let (_a, _r, l, mut host, u) = node();
    host.versions.remove("forge-agent-helper");
    let e = apply_in(&u, &l, &host).err();
    assert!(e.is_some_and(|e| e.message.contains("crashed")));

    // A helper reporting another version is refused too.
    host.versions.insert("forge-agent-helper", "forge-agent-helper 1.0.0".into());
    let e = apply_in(&u, &l, &host).err();
    assert!(e.is_some_and(|e| e.message.contains("forge-agent-helper")));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
    assert!(leftovers(&l).is_empty());
}

#[test]
fn a_second_update_while_one_runs_is_busy() -> TestResult {
    let (_a, _r, l, host, u) = node();
    ensure_private_dir(&l.state)?;
    let held = UpdateLock::acquire(&l.state)?;
    let e = apply_in(&u, &l, &host).err();
    assert_eq!(e.and_then(|e| e.code), Some(RefusalCode::Busy));
    drop(held);
    assert!(apply_in(&u, &l, &host).is_ok());

    Ok(())
}

#[test]
fn installed_hashes_make_a_retry_a_no_op() -> TestResult {
    let (_a, _r, l, host, u) = node();
    apply_in(&u, &l, &host).map_err(|e| e.message)?;
    let downloads = host.downloads.load(std::sync::atomic::Ordering::SeqCst);

    // Same command again (a retry): nothing downloaded or swapped; the
    // pending restart is asked for again.
    let again = apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert_eq!((again["updated"].as_bool(), again["restarting"].as_bool()), (Some(false), Some(true)));
    assert_eq!(host.downloads.load(std::sync::atomic::Ordering::SeqCst), downloads);
    assert_eq!(std::fs::read_to_string(prev(&l.agent_bin))?, "old agent", "the backup is kept");

    Ok(())
}

#[test]
fn an_older_version_needs_allow_downgrade() {
    let (_a, _r, l, mut host, u) = node();
    let old = UpdateSpec { version: "0.0.0".into(), ..u };
    host.versions = [
        ("forge-agent", "forge-agent 0.0.0".to_owned()),
        ("forge-agent-helper", "forge-agent-helper 0.0.0".to_owned()),
    ]
    .into();
    let e = apply_in(&old, &l, &host).err();
    assert_eq!(e.and_then(|e| e.code), Some(RefusalCode::Downgrade));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
    assert!(apply_in(&UpdateSpec { allow_downgrade: true, ..old }, &l, &host).is_ok());
    assert_eq!(installed(&l), ("new agent".into(), "new helper".into()));
}

#[test]
fn without_systemd_the_update_is_unsupported() {
    let (_a, _r, l, mut host, u) = node();
    host.unsupervised = true;
    assert_eq!(apply_in(&u, &l, &host).err().and_then(|e| e.code), Some(RefusalCode::Unsupported));
}

/// The state a crash leaves after the helper was swapped and before the
/// agent was: the intent marker, the new helper (old one as `.prev`), the
/// old agent.
fn crash_after_helper_swap(l: &Layout, u: &UpdateSpec) -> TestResult {
    ensure_private_dir(&l.state)?;
    let intent = Intent {
        from: "1.0.0".into(),
        to: u.version.clone(),
        files: vec![
            IntentFile { path: l.helper_bin.clone(), old: Some(sha(b"old helper")), new: u.helper_sha256.clone() },
            IntentFile { path: l.agent_bin.clone(), old: Some(sha(b"old agent")), new: u.agent_sha256.clone() },
        ],
    };
    write_nofollow(&l.state.join(INTENT), &serde_json::to_vec(&intent)?)?;
    let staged = l.state.join("staged-helper");
    std::fs::write(&staged, b"new helper")?;
    install_file(&staged, &l.helper_bin, &u.helper_sha256)?;

    Ok(())
}

#[test]
fn a_crash_after_the_helper_swap_is_undone_at_start() -> TestResult {
    let (_a, _r, l, host, u) = node();
    crash_after_helper_swap(&l, &u)?;
    assert_eq!(installed(&l), ("old agent".into(), "new helper".into()));
    assert_eq!(recover_in(&l, &host), Some("reverted"));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
    assert!(!l.state.join(INTENT).exists() && !l.state.join(PENDING).exists());
    assert_eq!(host.restarts.load(std::sync::atomic::Ordering::SeqCst), 1, "the reverted helper restarts");

    // Nothing left to recover; the retried update then goes through.
    assert_eq!(recover_in(&l, &host), None);
    apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert_eq!(installed(&l), ("new agent".into(), "new helper".into()));

    Ok(())
}

#[test]
fn a_crash_after_both_swaps_is_finished_at_start() -> TestResult {
    let (_a, _r, l, host, u) = node();
    crash_after_helper_swap(&l, &u)?;
    let staged = l.state.join("staged-agent");
    std::fs::write(&staged, b"new agent")?;
    install_file(&staged, &l.agent_bin, &u.agent_sha256)?;

    // Before the pending marker: the update completes.
    assert_eq!(recover_in(&l, &host), Some("finished"));
    assert_eq!(installed(&l), ("new agent".into(), "new helper".into()));
    assert_eq!(read_marker(&l.state.join(PENDING)).map(|p| p.to), Some(NEW.to_owned()));
    assert!(!l.state.join(INTENT).exists());

    Ok(())
}

#[test]
fn confirm_waits_while_a_swap_is_half_done_or_an_update_runs() -> TestResult {
    let (_a, _r, l, host, u) = node();
    crash_after_helper_swap(&l, &u)?;

    // The agent user plants its own marker copy and asks to confirm:
    // the `.prev` copies recovery needs must stay.
    std::fs::write(marker(&l.agent_dir), serde_json::to_vec(&pending())?)?;
    assert_eq!(confirm_in(&l)?["confirmed"], false);
    assert!(prev(&l.helper_bin).exists());
    assert_eq!(recover_in(&l, &host), Some("reverted"));
    let held = UpdateLock::acquire(&l.state)?;
    assert_eq!(confirm_in(&l)?["confirmed"], false);
    assert!(!rollback_in(&l, &host, "test"), "a rollback waits for the lock");
    drop(held);

    Ok(())
}

#[test]
fn undoing_a_swap_removes_a_file_the_update_added() -> TestResult {
    let (_a, _r, l, host, u) = node();
    ensure_private_dir(&l.state)?;
    std::fs::remove_file(&l.helper_bin)?;
    let intent = Intent {
        from: "1.0.0".into(),
        to: u.version.clone(),
        files: vec![
            IntentFile { path: l.helper_bin.clone(), old: None, new: u.helper_sha256.clone() },
            IntentFile { path: l.agent_bin.clone(), old: Some(sha(b"old agent")), new: u.agent_sha256.clone() },
        ],
    };
    write_nofollow(&l.state.join(INTENT), &serde_json::to_vec(&intent)?)?;
    let staged = l.state.join("staged-helper");
    std::fs::write(&staged, b"new helper")?;
    install_file(&staged, &l.helper_bin, &u.helper_sha256)?;
    assert_eq!(recover_in(&l, &host), Some("reverted"));
    assert!(!l.helper_bin.exists());
    assert_eq!(std::fs::read_to_string(&l.agent_bin)?, "old agent");

    Ok(())
}

#[test]
fn a_retried_command_resumes_an_interrupted_swap() -> TestResult {
    // The helper crashed mid-swap and the server sends the update again:
    // the half swap is undone first, then the update runs normally.
    let (_a, _r, l, host, u) = node();
    crash_after_helper_swap(&l, &u)?;
    let out = apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert_eq!(out["updated"], true);
    assert_eq!(installed(&l), ("new agent".into(), "new helper".into()));
    assert_eq!(std::fs::read_to_string(prev(&l.helper_bin))?, "old helper");
    assert!(leftovers(&l).is_empty());

    Ok(())
}

// ------------------------------------------------------------ error pins

/// The refusal code and text the helper sends for a failed update.
fn reply(r: Result<serde_json::Value, CommandError>) -> Option<(Option<RefusalCode>, String)> {
    r.err().map(|e| (e.code, e.message))
}

/// Each refused spec reaches the control plane with the kind and text it
/// had before the feature had its own error type.
#[test]
fn spec_refusals_keep_their_kind_and_text() {
    let not_http = "download base must be an http(s) URL without a query";
    let cases = [
        (UpdateSpec { agent_sha256: "zz".into(), ..spec() }, "Invalid", "invalid checksums"),
        (UpdateSpec { helper_sha256: "g".repeat(64), ..spec() }, "Invalid", "invalid checksums"),
        (UpdateSpec { arch: "mips".into(), ..spec() }, "Unsupported", "unsupported architecture"),
        (UpdateSpec { version: "1.0; rm -rf /".into(), ..spec() }, "Invalid", "invalid version"),
        (UpdateSpec { version: String::new(), ..spec() }, "Invalid", "invalid version"),
        (UpdateSpec { download_base: "not a url".into(), ..spec() }, "Invalid", "invalid download base"),
        (UpdateSpec { download_base: "file:///etc".into(), ..spec() }, "Invalid", not_http),
        (UpdateSpec { download_base: "https://x/?a=b".into(), ..spec() }, "Invalid", not_http),
    ];

    for (u, kind, text) in cases {
        assert_eq!(validate(&u).err().map(crate::error::seen), Some((kind, text.to_owned())));
    }
}

/// Each refusal of `apply` keeps its code and text: the control plane acts
/// on the code.
#[test]
fn update_refusals_keep_their_code_and_text() {
    let (_a, _r, l, mut host, u) = node();

    // A bad spec is refused before anything else, without a code.
    let bad = UpdateSpec { arch: "mips".into(), ..u.clone() };
    assert_eq!(reply(apply_in(&bad, &l, &host)), Some((None, "unsupported architecture".into())));

    host.unsupervised = true;
    let no_systemd = "self-update needs systemd on this node; reinstall the agent instead";
    assert_eq!(reply(apply_in(&u, &l, &host)), Some((Some(RefusalCode::Unsupported), no_systemd.into())));
    host.unsupervised = false;

    ensure_private_dir(&l.state).unwrap_or_else(|e| panic!("{e}"));
    let held = UpdateLock::acquire(&l.state).ok();
    assert!(held.is_some());
    let busy = "another agent update is running on this node";
    assert_eq!(reply(apply_in(&u, &l, &host)), Some((Some(RefusalCode::Busy), busy.into())));
    drop(held);

    let old = UpdateSpec { version: "0.0.0".into(), ..u.clone() };
    let downgrade = format!("0.0.0 is older than {}: not installed without allow_downgrade", crate::VERSION);
    assert_eq!(reply(apply_in(&old, &l, &host)), Some((Some(RefusalCode::Downgrade), downgrade)));
}

/// A download, checksum or dry-run failure keeps its text and has no code.
#[test]
fn verification_failures_keep_their_text() {
    let (_a, _r, l, mut host, u) = node();

    let wrong = UpdateSpec { helper_sha256: "c".repeat(64), ..u.clone() };
    assert_eq!(reply(apply_in(&wrong, &l, &host)), Some((None, "checksum mismatch: nothing was installed".into())));

    host.versions.insert("forge-agent-helper", "forge-agent-helper 1.0.0\n".into());
    let mismatch =
        format!("the new forge-agent-helper reports `forge-agent-helper 1.0.0`, expected {NEW}: nothing was installed");
    assert_eq!(reply(apply_in(&u, &l, &host)), Some((None, mismatch)));

    host.versions.remove("forge-agent-helper");
    assert_eq!(reply(apply_in(&u, &l, &host)), Some((None, "forge-agent-helper crashed".into())));

    host.files.remove("forge-agent");
    let url = "https://forge.example.com/agent/download/linux/x86_64/forge-agent";
    assert_eq!(reply(apply_in(&u, &l, &host)), Some((None, format!("404 {url}"))));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
}

/// A state folder that is a file is refused as `Denied`, and the update
/// reports the same text.
#[test]
fn a_state_folder_that_is_a_file_is_denied() {
    let (_a, _r, l, host, u) = node();
    std::fs::write(&l.state, b"not a folder").ok();
    let text = format!("{} is not a directory", l.state.display());

    assert_eq!(ensure_private_dir(&l.state).err().map(crate::error::seen), Some(("Denied", text.clone())));
    assert_eq!(reply(apply_in(&u, &l, &host)), Some((None, text)));
}

/// A copy that does not hash to the signed checksum is refused; a file
/// that cannot be hashed names its path.
#[test]
fn install_and_hash_failures_keep_their_kind_and_text() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| std::process::abort());
    let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
    std::fs::write(&src, b"new").ok();
    std::fs::write(&dst, b"old").ok();
    let new = sibling(&dst, ".new");
    let text = format!("{}: the copy does not match the checksum", new.display());

    assert_eq!(install_file(&src, &dst, &"0".repeat(64)).err().map(crate::error::seen), Some(("Failed", text)));
    assert_eq!(std::fs::read(&dst).ok(), Some(b"old".to_vec()));
    assert!(!new.exists());

    let missing = dir.path().join("missing").join("file");
    let gone = std::fs::File::open(&missing).err().map(|e| e.to_string()).unwrap_or_default();
    let text = format!("{}: {gone}", missing.display());
    assert_eq!(sha256_file(&missing).err().map(crate::error::seen), Some(("IoAt", text)));
}

/// A staged binary that cannot be started fails its dry run as `Failed`.
#[cfg(unix)]
#[test]
fn a_dry_run_that_cannot_start_keeps_its_kind_and_text() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| std::process::abort());
    let bin = dir.path().join("forge-agent");
    let text = format!("dry run: {}", std::io::Error::from_raw_os_error(2));

    assert_eq!(SystemHost.report_version(&bin).err().map(crate::error::seen), Some(("Failed", text)));
}
