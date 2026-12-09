use std::path::{Path, PathBuf};

use forge_core::Timestamp;
use forge_proto::messages::{ServerKey, ServerKeys};

use super::*;

const DAY: i64 = 24 * 3_600_000;

fn fp(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn key(n: u8, label: &str) -> ServerKey {
    ServerKey { sha256: fp(n), label: label.into() }
}

fn staged_set(dir: &Path, n: u8) -> PathBuf {
    let mut set = PinSet::default();
    set.add(&fp(n), LABEL_ENROLLMENT, 1).unwrap();
    let p = staged_path(dir);
    save(&p, &set).unwrap();

    p
}

#[test]
fn enrollment_as_the_agent_user_stages_the_root_owned_set() {
    let default = crate::config::StatePaths::default_dir();

    if cfg!(unix) {
        assert_eq!(enrollment_target(&default, false), staged_path(&default));
        assert_eq!(enrollment_target(&default, true), Path::new(SYSTEM_DIR).join(FILE));
    }

    let other = Path::new("/srv/agent-state");
    assert_eq!(enrollment_target(other, false), other.join(FILE));
    assert_eq!(enrollment_target(other, true), other.join(FILE));
}

#[test]
fn adopt_staged_moves_a_fresh_set_into_place() {
    let state = tempfile::tempdir().unwrap();
    let sys = tempfile::tempdir().unwrap();
    let system = sys.path().join("pins").join(FILE);
    let staged = staged_set(state.path(), 1);
    assert_eq!(adopt_staged(&staged, &system).unwrap(), Adoption::Adopted(1));
    assert_eq!(load(&system).unwrap().fingerprints(), vec![fp(1)]);
    assert!(!staged.exists(), "the staged file is removed");
    assert_eq!(adopt_staged(&staged, &system).unwrap(), Adoption::NothingStaged);
}

#[test]
fn adopt_staged_never_replaces_an_existing_set() {
    let state = tempfile::tempdir().unwrap();
    let sys = tempfile::tempdir().unwrap();
    let system = sys.path().join(FILE);
    let mut existing = PinSet::default();
    existing.add(&fp(2), "current", 1).unwrap();
    save(&system, &existing).unwrap();
    let staged = staged_set(state.path(), 3);
    assert_eq!(adopt_staged(&staged, &system).unwrap(), Adoption::KeptExisting);
    assert_eq!(load(&system).unwrap().fingerprints(), vec![fp(2)]);
    assert!(!staged.exists());
}

#[test]
fn adopt_staged_refuses_an_invalid_set() {
    let state = tempfile::tempdir().unwrap();
    let sys = tempfile::tempdir().unwrap();
    let system = sys.path().join(FILE);
    let staged = staged_path(state.path());
    std::fs::write(&staged, "[[server_keys]]\nsha256 = \"nothex\"\nlabel = \"x\"\nadded_ms = 1\n").unwrap();
    assert!(matches!(adopt_staged(&staged, &system), Err(PinError::Parse(..))));
    assert!(!system.exists(), "nothing is pinned from an invalid set");
    let too_many: String = (0..=u8::try_from(MAX_PINS).unwrap())
        .map(|i| format!("[[server_keys]]\nsha256 = \"{}\"\nlabel = \"x\"\nadded_ms = 1\n", fp(i)))
        .collect();
    std::fs::write(&staged, too_many).unwrap();
    assert!(matches!(adopt_staged(&staged, &system), Err(PinError::Parse(..))));
    assert!(!system.exists());
}

#[test]
fn the_agent_refuses_to_start_with_unadopted_pins() {
    let state = tempfile::tempdir().unwrap();
    let system = state.path().join("system").join(FILE);
    let staged = staged_set(state.path(), 4);
    assert!(check_adopted_at(&system, &staged, true).unwrap_err().to_string().contains("forge-agent-helper pin"));
    assert!(check_adopted_at(&system, &staged, false).is_ok(), "not root-owned: the staged file is ignored");
    adopt_staged(&staged, &system).unwrap();
    assert!(check_adopted_at(&system, &staged, true).is_ok());
}

#[test]
fn concurrent_writers_lose_no_change_and_never_corrupt_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    let n = u8::try_from(MAX_PINS).unwrap();
    std::thread::scope(|s| {
        for i in 0..n {
            let path = &path;
            s.spawn(move || {
                for _ in 0..20 {
                    update(path, |set| {
                        set.add(&fp(i), "manual", 1)?;
                        Ok((true, ()))
                    })
                    .unwrap();
                    load(path).unwrap();
                }
            });
        }
    });
    let set = load(&path).unwrap();
    assert_eq!(set.server_keys.len(), MAX_PINS, "every writer's key is kept");
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn reset_moves_only_an_unreadable_file_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    assert!(reset(&path, 5).unwrap().is_none(), "missing: nothing to reset");
    update(&path, |set| Ok((set.add(&fp(1), "manual", 1)?, ()))).unwrap();
    assert!(reset(&path, 5).unwrap().is_none(), "readable: kept");
    assert!(load(&path).unwrap().contains(&fp(1)));
    std::fs::write(&path, "server_keys = 7").unwrap();
    let e = load(&path).unwrap_err();
    let m = unreadable_message(&e, &path);
    assert!(m.contains("forge-agent pins reset") && m.contains("pins fetch"), "{m}");
    let backup = reset(&path, 5).unwrap().unwrap();
    assert_eq!(backup, dir.path().join("pins.toml.bad-5"));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), "server_keys = 7");
    assert!(load(&path).unwrap().is_empty());
}

#[test]
fn announcements_add_retire_and_prune() {
    let mut set = PinSet::default();
    assert!(set.apply_announcement(&[key(1, "current"), key(2, "next")], 0).unwrap());
    assert!(!set.apply_announcement(&[key(1, "current"), key(2, "next")], 10).unwrap(), "no change");

    // The server switched: 2 is current, 3 is next, 1 is retired but kept.
    assert!(set.apply_announcement(&[key(2, "current"), key(3, "next")], DAY).unwrap());
    assert_eq!(set.fingerprints(), [fp(1), fp(2), fp(3)]);
    assert_eq!(set.server_keys[0].retired_ms, Some(DAY));

    // A key added by hand is never retired by an announcement.
    set.add(&fp(9), "", DAY).unwrap();

    // 30 days after retiring, 1 is dropped.
    set.apply_announcement(&[key(2, "current"), key(3, "next")], DAY + 31 * DAY).unwrap();
    assert_eq!(set.fingerprints(), [fp(2), fp(3), fp(9)]);
    assert_eq!(set.server_keys[2].label, LABEL_MANUAL);
}

#[test]
fn the_set_holds_at_most_eight_keys() {
    let mut set = PinSet::default();

    for n in 1..=8 {
        set.add(&fp(n), "manual", 0).unwrap();
    }

    assert!(matches!(set.add(&fp(9), "x", 0), Err(PinError::Full)));
    assert!(matches!(set.apply_announcement(&[key(9, "next")], 0), Err(PinError::Full)));

    // A retired key makes room.
    let mut set = PinSet::default();
    set.apply_announcement(&[key(1, "current")], 0).unwrap();

    for n in 2..=8 {
        set.add(&fp(n), "manual", 0).unwrap();
    }

    set.apply_announcement(&[key(2, "current")], 1).unwrap();
    assert!(set.add(&fp(9), "x", 2).unwrap());
    assert!(!set.contains(&fp(1)) && set.contains(&fp(9)));

    // A file with more than eight is refused.
    let mut big = PinSet::default();

    for n in 1..=9 {
        big.server_keys.push(Pin { sha256: fp(n), label: "x".into(), added_ms: 0, retired_ms: None });
    }

    assert!(PinSet::parse(&big.to_toml().unwrap(), "t").is_err());
}

#[test]
fn fingerprints_and_files_are_checked() {
    let mut set = PinSet::default();
    assert!(set.add("sha256:nothex", "x", 0).is_err());
    assert!(set.add(&format!("sha256:{}", fp(10).to_uppercase()), "x", 0).unwrap());
    assert_eq!(set.fingerprints(), [fp(10)]);
    assert!(set.remove(&fp(10)).unwrap() && set.is_empty());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    assert!(load(&path).unwrap().is_empty(), "missing: empty");
    set.add(&fp(1), "x", 0).unwrap();
    save(&path, &set).unwrap();
    assert_eq!(load(&path).unwrap(), set);
    std::fs::write(&path, vec![b'#'; usize::try_from(MAX_FILE).unwrap() + 1]).unwrap();
    assert!(load(&path).is_err(), "too large");
    std::fs::write(&path, "server_keys = [{ sha256 = \"zz\", label = \"x\", added_ms = 0 }]").unwrap();
    assert!(load(&path).is_err(), "bad fingerprint");
}

#[test]
fn only_a_signed_announcement_for_this_node_is_applied() {
    let forge = forge_proto::CommandSigner::generate().unwrap();
    let now = Timestamp(1_800_000_000_000);
    let keys = forge_proto::messages::ServerKeys {
        server_id: "srv-1".into(),
        issued_at_ms: now.0,
        keys: vec![key(1, "current"), key(2, "next")],
        sequence: 0,
        revoked: vec![],
    };
    let signed = forge.sign_server_keys(&keys);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    let attacker = forge_proto::CommandSigner::generate().unwrap();
    assert!(apply_signed(&path, &attacker.sign_server_keys(&keys), &forge.public_key(), "srv-1", now).is_err());
    assert!(apply_signed(&path, &signed, &forge.public_key(), "srv-2", now).is_err());
    assert!(load(&path).unwrap().is_empty());
    assert!(apply_signed(&path, &signed, &forge.public_key(), "srv-1", now).unwrap());
    assert_eq!(load(&path).unwrap().fingerprints(), [fp(1), fp(2)]);
}

fn announced(sequence: u64, keys: Vec<ServerKey>, revoked: &[u8]) -> ServerKeys {
    ServerKeys {
        server_id: "srv-1".into(),
        issued_at_ms: 0,
        keys,
        sequence,
        revoked: revoked.iter().map(|n| fp(*n)).collect(),
    }
}

#[test]
fn older_or_conflicting_announcements_are_refused() {
    let mut set = PinSet::default();
    assert!(set.apply_verified(&announced(2, vec![key(1, "current"), key(2, "next")], &[]), 0).unwrap());
    assert_eq!(set.sequence, 2);

    // The same announcement again (a later heartbeat): nothing to do.
    assert!(!set.apply_verified(&announced(2, vec![key(2, "next"), key(1, "current")], &[]), 5).unwrap());

    // Same sequence, other keys: a forged or replayed set.
    assert!(matches!(set.apply_verified(&announced(2, vec![key(7, "current")], &[]), 6), Err(PinError::Replayed(2))));

    // Older: refused, also an old server's unsequenced one.
    assert!(matches!(set.apply_verified(&announced(1, vec![key(7, "current")], &[]), 7), Err(PinError::Stale { .. })));
    assert!(set.apply_verified(&announced(0, vec![key(7, "current")], &[]), 7).is_err());
    assert_eq!(set.fingerprints(), [fp(1), fp(2)]);

    // Newer: applied.
    assert!(set.apply_verified(&announced(3, vec![key(2, "current"), key(3, "next")], &[]), 8).unwrap());

    // The file round-trips with its sequence.
    let again = PinSet::parse(&set.to_toml().unwrap(), "t").unwrap();
    assert_eq!(again, set);
}

#[test]
fn revoked_keys_are_removed_at_once_and_never_readded() {
    let mut set = PinSet::default();
    set.apply_verified(&announced(1, vec![key(1, "current"), key(2, "next")], &[]), 0).unwrap();
    set.add(&fp(1), "manual", 0).unwrap();

    // Revoking 1: gone now, not retired; even a hand-added pin.
    assert!(set.apply_verified(&announced(2, vec![key(2, "current"), key(3, "next")], &[1]), 1).unwrap());
    assert_eq!(set.fingerprints(), [fp(2), fp(3)]);
    assert!(set.is_revoked(&fp(1)));

    // A later announcement naming it again does not pin it.
    set.apply_verified(&announced(3, vec![key(1, "current"), key(3, "next")], &[]), 2).unwrap();
    assert!(!set.contains(&fp(1)));

    // By hand only with force.
    assert!(matches!(set.add_checked(&fp(1), "x", 3, false), Err(PinError::Revoked(_))));
    assert!(set.add_checked(&fp(1), "x", 3, true).unwrap());
    assert!(set.contains(&fp(1)) && !set.is_revoked(&fp(1)));
}

#[test]
fn the_mismatch_message_says_what_to_do() {
    let m = mismatch_message(&fp(0xab), &[fp(1)], "192.0.2.10:3843");
    assert!(m.starts_with("server key sha256:abababab…abab is not pinned (pinned: sha256:01010101…0101)"), "{m}");
    assert!(m.contains("forge-agent pins add <fingerprint>") && m.ends_with("answering on 192.0.2.10:3843."));
}
