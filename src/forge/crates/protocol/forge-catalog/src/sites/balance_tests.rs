//! Weights of upstreams, on the default rule and on path rules, and the word
//! `private` in an allow list.

use std::collections::BTreeMap;

use serde_json::json;

use super::*;

const OLD: &str = "10.0.0.11:8080";
const NEW: &str = "10.0.0.11:20000";

fn site(rules: serde_json::Value) -> SiteSpec {
    serde_json::from_value(json!({
        "name": "shop", "domains": ["shop.example.com"], "upstreams": ["10.0.0.9:80"], "rules": rules,
    }))
    .unwrap()
}

fn rule(path: &str) -> serde_json::Value {
    json!({ "path": path, "upstreams": [OLD, NEW] })
}

fn split(old: u32, new: u32) -> BTreeMap<String, u32> {
    BTreeMap::from([(OLD.to_owned(), old), (NEW.to_owned(), new)])
}

#[test]
fn a_path_rule_renders_its_weights() {
    let mut s = site(json!([rule("/api/")]));
    s.rules[0].weights = split(90, 10);
    s.validate().unwrap();
    let c = s.render(false);

    assert!(
        c.contains(
            "upstream forge_shop_r1 {\n    server 10.0.0.11:8080 weight=90 max_fails=3 fail_timeout=10s;\n    \
             server 10.0.0.11:20000 weight=10 max_fails=3 fail_timeout=10s;\n"
        ),
        "{c}"
    );
    assert!(c.contains("server 10.0.0.9:80 max_fails=3"), "the default rule has none: {c}");
}

/// Nginx counts a server without a weight as 1: next to 90 and 10 it would
/// get one request in a hundred.
#[test]
fn a_server_without_a_weight_is_written_as_100_next_to_weighted_ones() {
    let mut s = site(json!([rule("/api/")]));
    let other = "10.0.0.12:8080".to_owned();
    s.rules[0].upstreams.push(other.clone());
    s.rules[0].weights = split(90, 10);
    s.upstreams = vec![OLD.into(), NEW.into(), other];
    s.weights = split(90, 10);
    s.validate().unwrap();

    assert_eq!(s.render(false).matches("server 10.0.0.12:8080 weight=100 max_fails=3").count(), 2);
}

/// All at 100, listed or not: the file stays as it was before weights.
#[test]
fn equal_default_weights_are_not_written() {
    let plain = site(json!([rule("/api/")]));
    let mut listed = plain.clone();
    listed.rules[0].weights = split(100, 100);

    assert_eq!(listed.render(false), plain.render(false));
    assert!(!plain.render(false).contains("weight="));
}

#[test]
fn rules_with_other_weights_do_not_share_an_upstream() {
    let mut s = site(json!([rule("/a/"), rule("/b/"), rule("/c/")]));
    s.rules[0].weights = split(90, 10);
    s.rules[2].weights = split(90, 10);
    let c = s.render(false);

    assert_eq!(c.matches("upstream forge_shop_r").count(), 2, "{c}");
    assert_eq!(c.matches("proxy_pass http://forge_shop_r1;").count(), 2, "{c}");
    assert_eq!(c.matches("proxy_pass http://forge_shop_r2;").count(), 1, "{c}");
}

/// An agent without the `rule_weights` fact refuses the field, so it is only
/// there when it says something.
#[test]
fn a_rule_without_weights_does_not_mention_them() {
    let s = site(json!([rule("/api/")]));
    assert!(!serde_json::to_string(&s).unwrap().contains("weights"));
}

#[test]
fn weights_of_a_rule_are_checked() {
    let mut s = site(json!([rule("/api/")]));
    s.rules[0].weights = BTreeMap::from([("10.9.9.9:1".to_owned(), 5)]);
    let e = s.validate().unwrap_err();
    assert_eq!(e, "rule `/api/`: weight for `10.9.9.9:1`, which is not an active upstream");

    s.rules[0].weights = split(0, 100);
    assert!(s.validate().unwrap_err().contains("must be 1–1000"));
}

/// Nginx: `balancing method does not support parameter "backup"`.
#[test]
fn ip_hash_with_a_standby_is_refused() {
    let mut s = site(json!([rule("/api/")]));
    s.balance = Balance::IpHash;
    s.validate().unwrap();
    s.standby = vec!["10.0.0.10:80".into()];
    let e = s.validate().unwrap_err();
    assert!(e.starts_with("IP hash balancing cannot be used with standby targets"), "{e}");

    s.standby.clear();
    s.rules[0].balance = Balance::IpHash;
    s.rules[0].standby = vec!["10.0.0.10:80".into()];
    let e = s.validate().unwrap_err();
    assert!(e.starts_with("rule `/api/`: IP hash balancing cannot be used"), "{e}");
}

#[test]
fn private_in_an_allow_list_becomes_addresses() {
    let mut s = site(json!([]));
    s.access.allow = vec!["198.51.100.7".into(), "10.0.0.0/8".into(), ALLOW_PRIVATE.into()];
    assert!(s.validate().is_err(), "an edge never sees the word");

    s.access.expand_private();
    s.validate().unwrap();
    assert_eq!(s.access.allow[0], "198.51.100.7", "other addresses stay");
    assert_eq!(s.access.allow[1..], PRIVATE_RANGES);

    let c = s.render(false);
    assert!(c.contains("    allow 100.64.0.0/10;\n    allow ::1;\n    allow fc00::/7;\n    deny all;\n"), "{c}");

    // Without the word nothing changes.
    let mut own = site(json!([]));
    own.access.allow = vec!["10.0.0.0/8".into()];
    let before = own.clone();
    own.access.expand_private();
    assert_eq!(own, before);
}
