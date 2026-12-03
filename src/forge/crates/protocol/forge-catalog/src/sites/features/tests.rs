use super::*;

#[test]
fn urls_paths_and_hashes() {
    for ok in ["https://example.com", "http://example.com:8080/a/b?x=1", "https://10.0.0.1/"] {
        assert!(valid_url(ok).is_ok(), "{ok}");
    }

    for bad in ["ftp://x.com", "https://x.com/a b", "https://x.com/;", "https://x.com/$host", "https://", "x.com"] {
        assert!(valid_url(bad).is_err(), "{bad}");
    }

    assert!(valid_path("/api/", MatchKind::Prefix).is_ok());
    assert!(valid_path("/a/../b", MatchKind::Prefix).is_err());
    assert!(valid_path("\\.php$", MatchKind::Regex).is_ok());
    assert!(valid_path("a\" { root /;", MatchKind::Regex).is_err());
    assert!(valid_dir("/srv/www/site").is_ok());

    for bad in ["/", "srv", "/srv/../etc", "/srv//x", "/srv/x;", "/srv/a b"] {
        assert!(valid_dir(bad).is_err(), "{bad}");
    }

    let h = format!("$6$saltsalt${}", "a".repeat(86));
    assert!(valid_crypt_hash(&h));
    assert!(valid_crypt_hash(&format!("$6$rounds=5000$salt${}", "b".repeat(86))));
    assert!(!valid_crypt_hash("$1$x$y"));
    assert!(!valid_crypt_hash(&format!("$6$sa:lt${}", "a".repeat(86))));
    assert!(valid_ip_or_cidr("192.0.2.0/24") && valid_ip_or_cidr("2001:db8::/32") && !valid_ip_or_cidr("all"));
}

#[test]
fn passwords_are_never_serialized_or_printed() {
    let u: BasicAuthUser =
        serde_json::from_str(r#"{"user":"ops","password":"hunter2"}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(u.password.as_deref(), Some("hunter2"));
    assert!(!serde_json::to_string(&u).unwrap_or_default().contains("hunter2"));
    assert!(!format!("{u:?}").contains("hunter2"));
}
