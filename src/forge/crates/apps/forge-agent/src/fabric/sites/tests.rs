use super::DnsOp;

/// A fake `nginx` whose `-t` fails when any written file contains `BAD`.
#[cfg(unix)]
fn fake_nginx(dir: &std::path::Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("nginx");
    let script = format!(
        "#!/bin/sh\nif grep -rq BAD {}; then echo 'emerg: BAD' >&2; exit 1; fi\nexit 0\n",
        dir.join("conf").display()
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    bin.display().to_string()
}

#[cfg(unix)]
#[tokio::test]
async fn swap_keeps_a_passing_config_and_restores_a_failing_one() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = fake_nginx(tmp.path());
    let conf = tmp.path().join("conf");
    let conf_s = conf.display().to_string();
    let nginx = super::Nginx { bin: &bin, dirs: &[conf_s.as_str()], reload: false };
    let site = conf.join("site.conf").display().to_string();
    let custom = conf.join("custom.conf").display().to_string();
    super::swap_with(&nginx, &[(site.clone(), Some("good 1".into())), (custom.clone(), Some("c1".into()))])
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&site).unwrap(), "good 1");

    // A failing test restores both files as they were.
    let err = super::swap_with(&nginx, &[(site.clone(), Some("good 2".into())), (custom.clone(), Some("BAD".into()))])
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("previous configuration restored") && err.contains("BAD"), "{err}");
    assert_eq!(std::fs::read_to_string(&site).unwrap(), "good 1");
    assert_eq!(std::fs::read_to_string(&custom).unwrap(), "c1");

    // A new file that fails is removed again; a removal that passes stays removed.
    let extra = conf.join("extra.conf").display().to_string();
    assert!(super::swap_with(&nginx, &[(extra.clone(), Some("BAD".into()))]).await.is_err());
    assert!(!std::path::Path::new(&extra).exists());
    super::swap_with(&nginx, &[(custom.clone(), None)]).await.unwrap();
    assert!(!std::path::Path::new(&custom).exists());
}

#[tokio::test]
async fn tails_only_the_last_lines_and_reports_missing_logs() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("x.log");
    let body: String = (0..1500).map(|i| format!("line {i}\n")).collect();
    std::fs::write(&p, body).unwrap();
    let v = super::tail(&p.display().to_string()).await.unwrap();
    let log = v["log"].as_str().unwrap();
    assert_eq!(log.lines().count(), 1000);
    assert!(log.starts_with("line 500") && log.ends_with("line 1499"));
    let missing = super::tail(&tmp.path().join("nope.log").display().to_string()).await.unwrap();
    assert_eq!(missing["missing"], true);
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(cache.join("a/b")).unwrap();
    std::fs::write(cache.join("f"), "x").unwrap();
    let r = super::clear_cache(&cache.display().to_string()).await.unwrap();
    assert_eq!(r["removed"], 2);
    assert!(cache.exists() && std::fs::read_dir(&cache).unwrap().next().is_none());
}

#[test]
fn reads_certbot_expiry() {
    let out = "Found the following certs:\n  Certificate Name: shop.example.com\n    Domains: shop.example.com\n    Expiry Date: 2027-02-08 12:00:00+00:00 (VALID: 89 days)\n";
    assert_eq!(super::parse_expiry(out), Some(("2027-02-08 12:00:00+00:00".into(), 89)));
    let gone = "    Expiry Date: 2026-01-01 00:00:00+00:00 (INVALID: EXPIRED)\n";
    assert_eq!(super::parse_expiry(gone).map(|x| x.1), Some(-1));
    assert_eq!(super::parse_expiry("No certificates found."), None);
}

/// The messages the helper reports for refused DNS operations, byte for byte.
#[test]
fn dns_refusal_messages_are_pinned() {
    let zone = |z: &str| DnsOp::Records { zone: z.into() };
    assert_eq!(
        zone("example.com").validate().unwrap_err().to_string(),
        "invalid zone `example.com` (use example.com.)"
    );

    let set = |name: &str, t: &str, ttl: u32| DnsOp::SetRecords {
        zone: "example.com.".into(),
        name: name.into(),
        rtype: t.into(),
        ttl,
        contents: vec!["x".into()],
    };
    let msg = |op: DnsOp| op.validate().unwrap_err().to_string();
    assert_eq!(msg(set("a.other.com.", "A", 300)), "`a.other.com.` must be a fully qualified name inside example.com.");
    assert_eq!(msg(set("a.example.com.", "PTR", 300)), "record type PTR is not supported");
    assert_eq!(msg(set("a.example.com.", "A", 1)), "ttl 30–604800 and 1–50 values");
    let ns = DnsOp::CreateZone { zone: "example.com.".into(), nameservers: vec!["ns1".into()] };
    assert_eq!(msg(ns), "name servers must be fully qualified (ns1.example.com.)");
    let del = DnsOp::DeleteRecords { zone: "example.com.".into(), name: "a.example.com.".into(), rtype: "PTR".into() };
    assert_eq!(msg(del), "invalid record");
}

/// A tail of an unreadable path reports `"{path}: {error}"`.
#[cfg(unix)]
#[tokio::test]
async fn io_messages_name_the_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().display().to_string();
    let err = super::tail(&dir).await.unwrap_err().to_string();
    assert!(err.starts_with(&format!("{dir}: ")), "{err}");
}

#[test]
fn dns_ops_are_validated() {
    let set = |name: &str, t: &str, c: &str| DnsOp::SetRecords {
        zone: "example.com.".into(),
        name: name.into(),
        rtype: t.into(),
        ttl: 300,
        contents: vec![c.into()],
    };
    assert!(set("shop.example.com.", "A", "203.0.113.10").validate().is_ok());
    assert!(set("shop.other.com.", "A", "203.0.113.10").validate().is_err(), "outside the zone");
    assert!(set("shop.example.com.", "PTR", "x").validate().is_err());
    assert!(set("shop.example.com.", "TXT", "a\nb").validate().is_err());
    assert!(DnsOp::CreateZone { zone: "example.com".into(), nameservers: vec![] }.validate().is_err(), "trailing dot");
}
