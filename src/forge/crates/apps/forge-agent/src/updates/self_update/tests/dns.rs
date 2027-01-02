//! forge-dns in an agent update (D-295).

use std::sync::atomic::Ordering::SeqCst;

use super::*;

/// [`node`] with an old forge-dns installed and a new one on offer.
fn dns_node() -> (tempfile::TempDir, tempfile::TempDir, Layout, FakeHost, UpdateSpec) {
    let (agent, root, l, mut host, u) = node();
    std::fs::write(&l.dns_bin, b"old dns").ok();
    host.files.insert("forge-dns", b"new dns".to_vec());
    host.versions.insert("forge-dns", format!("forge-dns {NEW}\n"));
    let u = UpdateSpec { dns_sha256: Some(sha(b"new dns")), ..u };

    (agent, root, l, host, u)
}

fn dns(l: &Layout) -> String {
    std::fs::read_to_string(&l.dns_bin).unwrap_or_default()
}

#[test]
fn an_update_replaces_an_installed_forge_dns() -> TestResult {
    let (_a, _r, l, host, u) = dns_node();
    apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert_eq!((dns(&l), host.dns_restarts.load(SeqCst)), ("new dns".into(), 1));
    assert_eq!(installed(&l), ("new agent".into(), "new helper".into()));
    assert!(leftovers(&l).is_empty());

    // A retry finds everything installed.
    assert_eq!(apply_in(&u, &l, &host).map_err(|e| e.message)?["updated"], false);
    assert_eq!(host.dns_restarts.load(SeqCst), 1);

    Ok(())
}

#[test]
fn forge_dns_is_left_alone_when_absent_current_or_not_offered() -> TestResult {
    // Not installed: an update does not add it.
    let (_a, _r, l, host, u) = dns_node();
    std::fs::remove_file(&l.dns_bin)?;
    apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert!(!l.dns_bin.exists());
    assert_eq!((host.downloads.load(SeqCst), host.dns_restarts.load(SeqCst)), (2, 0));

    // The offered build is installed already.
    let (_a, _r, l, host, u) = dns_node();
    std::fs::write(&l.dns_bin, b"new dns")?;
    apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert_eq!((host.downloads.load(SeqCst), host.dns_restarts.load(SeqCst)), (2, 0));

    // A control plane that names none.
    let (_a, _r, l, host, u) = dns_node();
    apply_in(&UpdateSpec { dns_sha256: None, ..u }, &l, &host).map_err(|e| e.message)?;
    assert_eq!((dns(&l), host.dns_restarts.load(SeqCst)), ("old dns".into(), 0));

    Ok(())
}

#[test]
fn a_bad_forge_dns_installs_nothing() {
    let (_a, _r, l, mut host, u) = dns_node();
    let wrong = UpdateSpec { dns_sha256: Some("c".repeat(64)), ..u.clone() };
    assert!(apply_in(&wrong, &l, &host).is_err_and(|e| e.message.contains("checksum mismatch")));
    host.versions.remove("forge-dns");
    assert!(apply_in(&u, &l, &host).is_err_and(|e| e.message.contains("crashed")));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
    assert_eq!((dns(&l), host.dns_restarts.load(SeqCst)), ("old dns".into(), 0));
    assert!(leftovers(&l).is_empty() && !l.state.join(PENDING).exists());
}

#[test]
fn a_rollback_restores_forge_dns_with_the_agent() -> TestResult {
    let (_a, _r, l, host, u) = dns_node();
    apply_in(&u, &l, &host).map_err(|e| e.message)?;
    assert!(rollback_in(&l, &host, "test"));
    assert_eq!(installed(&l), ("old agent".into(), "old helper".into()));
    assert_eq!((dns(&l), host.dns_restarts.load(SeqCst)), ("old dns".into(), 2));

    Ok(())
}

#[test]
fn a_crash_before_the_forge_dns_swap_is_undone() -> TestResult {
    let (_a, _r, l, host, u) = dns_node();
    crash_after_helper_swap(&l, &u)?;
    let path = l.state.join(INTENT);
    let mut intent: Intent = serde_json::from_slice(&std::fs::read(&path)?)?;
    intent.files.push(IntentFile { path: l.dns_bin.clone(), old: Some(sha(b"old dns")), new: sha(b"new dns") });
    write_nofollow(&path, &serde_json::to_vec(&intent)?)?;
    assert_eq!(recover_in(&l, &host), Some("reverted"));
    assert_eq!((dns(&l), installed(&l).1), ("old dns".into(), "old helper".into()));

    Ok(())
}
