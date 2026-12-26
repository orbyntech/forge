use std::collections::BTreeMap;

use super::*;

/// Installer secrets go through a locked-down option file, never the
/// command line (every process list shows command lines).
#[test]
fn the_winget_runner_keeps_secrets_off_the_command_line() {
    assert!(!WINGET_RUNNER.contains("--superpassword"), "PostgreSQL password on the command line");
    assert!(WINGET_RUNNER.contains("--optionfile"));
    let lock = WINGET_RUNNER.find("icacls $script:OptFile").unwrap();
    let write = WINGET_RUNNER.find("Set-Content -Path $script:OptFile").unwrap();
    assert!(lock < write, "the option file is locked down before the secret is written");
    assert!(WINGET_RUNNER.contains("finally {\n    if ($script:OptFile) { Remove-Item"), "removed after winget");
}

fn m(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
    kv.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
}

/// Two installs on one node (or unattended-upgrades) must not fail on the
/// dpkg lock: every apt run waits for it (issue #17).
#[test]
fn every_apt_run_waits_for_the_dpkg_lock() {
    assert!(PRELUDE.contains(r#"APT_LOCK="-o DPkg::Lock::Timeout="#));
    let sources = std::iter::once(PRELUDE).chain(CATALOG.iter().map(|p| p.recipe));

    for src in sources {
        for line in src.lines().filter(|l| !l.trim_start().starts_with('#')) {
            for (i, _) in line.match_indices("apt-get ") {
                let before = &line[..i];
                let after = &line[i + "apt-get ".len()..];

                if before.ends_with("step ") || before.ends_with("command -v ") {
                    continue;
                }

                assert!(after.starts_with("$APT_LOCK"), "apt-get without $APT_LOCK: {line}");
            }
        }
    }
}

#[test]
fn catalog_is_consistent() {
    // sh rejects CRLF scripts (`set: Illegal option -`).
    assert!(!PRELUDE.contains('\r'), "the prelude has CRLF line endings");
    let mut ids = std::collections::HashSet::new();

    for p in CATALOG {
        assert!(ids.insert(p.id), "duplicate id {}", p.id);
        assert!(!p.versions.is_empty(), "{} has no versions", p.id);
        assert!(p.recipe.contains("pkg_install()"), "{} recipe lacks pkg_install", p.id);
        assert!(!p.recipe.contains('\r'), "{} recipe has CRLF line endings", p.id);

        for r in p.requires {
            assert!(find(r).is_some(), "{} requires unknown {r}", p.id);
        }

        for prm in p.params {
            prm.check(prm.default).or_else(|e| if prm.must_accept { Ok(()) } else { Err(e) }).unwrap();
        }
    }
}

#[test]
fn validation_rejects_anything_unexpected() {
    assert!(validate("postgresql", "17", "install", &m(&[("port", "5433")])).is_ok());
    assert!(validate("nope", "1", "install", &m(&[])).is_err());
    assert!(validate("postgresql", "9.6", "install", &m(&[])).is_err());
    assert!(validate("postgresql", "17", "exec", &m(&[])).is_err());
    assert!(validate("postgresql", "17", "install", &m(&[("port", "5432; rm -rf /")])).is_err());
    assert!(validate("postgresql", "17", "install", &m(&[("evil", "1")])).is_err());
    assert!(validate("php", "8.3", "install", &m(&[("extensions", "gd,$(id)")])).is_err());
    let pinned = validate("postgresql", "17", "upgrade", &m(&[("build", "17.6-1.pgdg24.04+1")])).unwrap();
    assert_eq!(pinned.env["FORGE_PKG_BUILD"], "17.6-1.pgdg24.04+1");
    assert!(validate("postgresql", "17", "upgrade", &m(&[("build", "17; id")])).is_err());
    assert!(validate("postgresql", "17", "start", &m(&[("build", "17.6")])).is_err());
    assert!(updatable(find("postgresql").unwrap()));

    // Every package can say which version runs and which are newer.
    assert!(CATALOG.iter().all(updatable));
}

#[test]
fn an_exact_version_belongs_to_its_channel_and_kind() {
    fn install(pkg: &str, channel: &str, build: &str) -> Result<Validated, String> {
        let params: &[(&str, &str)] =
            if pkg == "sqlserver" { &[("build", build), ("accept_eula", "true")] } else { &[("build", build)] };

        validate(pkg, channel, "install", &m(params))
    }

    assert!(install("postgresql", "17", "17.10-1.pgdg24.04+1").is_ok());
    assert!(install("postgresql", "17", "18.1-1.pgdg24.04+1").is_err(), "another line");
    assert!(install("docker", "stable", "5:29.10.2-1~ubuntu.24.04~noble").is_ok());
    assert!(install("sqlserver", "2022", "2022-CU21-ubuntu-22.04").is_ok());
    assert!(install("sqlserver", "2022", "2025-CU1-ubuntu-24.04").is_err(), "another line");
    assert!(install("sqlserver", "2022", "2022-CU21-rhel-9.1").is_err(), "another image flavour");
    assert!(install("rustfs", "latest", "1.1.0").is_ok());

    for bad in ["1.1.0; id", "1.1.0$(id)", "../1.1.0", "1.1.0@sha256:ab", "main", "", "-1", "1.1.0 --privileged"] {
        assert!(install("rustfs", "latest", bad).is_err(), "{bad}");
        assert!(install("docker", "stable", &format!("{bad} ")).is_err(), "{bad}");
    }
}

#[test]
fn only_packages_without_data_go_back() {
    let back = |pkg, channel, build| validate(pkg, channel, "rollback", &m(&[("build", build)]));
    assert!(back("nginx", "stable", "1.24.0-2ubuntu7.1").is_ok());
    assert!(back("postgresql", "17", "17.6-1.pgdg24.04+1").is_err());
    assert!(back("rustfs", "latest", "1.0.0").is_err());
    assert!(validate("nginx", "stable", "rollback", &m(&[])).is_err(), "it names the version");
}

#[test]
fn update_sizes_know_image_tags() {
    let sql = find("sqlserver").unwrap();
    assert_eq!(update_kind(sql, "2022-CU20-ubuntu-22.04", "2022-CU21-ubuntu-22.04"), Some(versions::UpdateKind::Patch));
    assert_eq!(update_kind(sql, "2022-CU21-ubuntu-22.04", "2025-CU1-ubuntu-24.04"), Some(versions::UpdateKind::Major));
    let rustfs = find("rustfs").unwrap();
    assert_eq!(update_kind(rustfs, "1.0.0", "1.1.0"), Some(versions::UpdateKind::Minor));
    assert_eq!(update_kind(rustfs, "1.1.0", "1.0.0"), None);
    assert_eq!(update_kind(rustfs, "latest", "1.0.0"), None);
}

/// Listing versions covers every channel in one script and never installs.
#[test]
fn the_version_list_script_covers_every_channel() {
    let pkg = find("postgresql").unwrap();
    let s = script(pkg, AVAILABLE);

    for channel in pkg.versions {
        assert!(s.contains(&format!("VERSION='{channel}'")), "{channel}");
    }

    assert!(!s.contains("forge_dispatch \"$@\""));
    assert!(READ_ONLY_ACTIONS.contains(&AVAILABLE));
}

#[test]
fn licences_must_be_accepted_to_install() {
    assert!(validate("sqlserver", "2022", "install", &m(&[])).is_err());
    let ok = validate("sqlserver", "2022", "install", &m(&[("accept_eula", "true")])).unwrap();
    assert_eq!(ok.env["FORGE_P_ACCEPT_EULA"], "true");
    assert_eq!(ok.env["FORGE_P_PORT"], "1433");
    assert!(validate("sqlserver", "2022", "status", &m(&[])).is_ok());
}

#[test]
fn windows_runner_gets_winget_ids() {
    let v = validate("dotnet", "8.0", "versions", &m(&[("flavor", "sdk")])).unwrap();
    let env = winget_env(&v).unwrap();
    assert_eq!(env["FORGE_WINGET"], "Microsoft.DotNet.{flavor}.{major}");
    assert_eq!(env["FORGE_ACTION"], "versions");
    assert_eq!(env["FORGE_P_FLAVOR"], "sdk");
    assert!(winget_env(&validate("redis", "distro", "status", &m(&[])).unwrap()).is_none());
    assert!(updatable(find("postgresql").unwrap()));
}

#[test]
fn manifests_serialize_without_recipes() {
    let v = serde_json::to_value(CATALOG).unwrap();
    assert!(v[0].get("recipe").is_none());
    assert_eq!(v[0]["category"], "runtimes");
}
