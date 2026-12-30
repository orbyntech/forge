use super::*;
use crate::sites::SiteSpec;

fn site(extra: serde_json::Value) -> SiteSpec {
    let mut v = serde_json::json!({
        "name": "shop", "domains": ["shop.example.com"], "upstreams": ["192.0.2.10:8080"],
        "tls": "acme", "acme_email": "ops@example.com", "hsts": false,
    });
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());

    serde_json::from_value(v).unwrap()
}

fn profile() -> NginxSettings {
    NginxSettings { real_ip_from: vec!["192.0.2.0/24".into()], rate_limit: 20, ..NginxSettings::default() }
}

#[test]
fn every_server_block_gets_the_settings_once() {
    let s = site(serde_json::json!({ "force_https": false }));
    let c = with_profile(&s.render(true), "", Some(&profile()));

    assert_eq!(c.matches("    keepalive_timeout 65s;\n").count(), 2, "{c}");
    assert_eq!(c.matches("    server_tokens off;\n").count(), 2);
    assert_eq!(c.matches("    limit_req zone=forge_global burst=40 nodelay;\n").count(), 2);
    assert_eq!(c.matches("    set_real_ip_from 192.0.2.0/24;\n").count(), 2);
    assert_eq!(c.matches("add_header Strict-Transport-Security").count(), 1, "HTTPS only: {c}");

    assert_eq!(with_profile(&c, "", Some(&profile())), c, "a second time changes nothing");
    assert_eq!(with_profile(&c, "", None), s.render(true), "and it can be taken out again");
}

/// Nginx refuses a directive twice in one block, also through an include.
#[test]
fn what_the_endpoint_sets_itself_stays() {
    let s = site(serde_json::json!({ "gzip": { "level": 4 }, "hsts": true }));
    let custom = "keepalive_timeout 5s;\nlocation /x { gzip_types text/css; server_tokens on; }";
    let c = with_profile(&s.render(true), custom, Some(&profile()));
    let https = c.rsplit("\nserver {").next().unwrap();

    assert!(!c.contains("keepalive_timeout 65s"), "{c}");
    assert_eq!(https.matches("    gzip on;\n").count(), 1, "{https}");
    assert_eq!(https.matches("    gzip_types ").count(), 1);
    assert!(https.contains("    server_tokens off;\n"), "one inside a location is another place");
    assert_eq!(https.matches("add_header Strict-Transport-Security").count(), 1);
}

/// Sites of others on the node keep their own answers (D-355).
#[test]
fn nothing_for_every_site_is_left_in_the_global_file() {
    let c = profile().render();

    for name in ["add_header", "client_max_body_size", "proxy_read_timeout", "keepalive_timeout", "gzip", "set_real_ip"]
    {
        assert!(!c.contains(name), "{name}: {c}");
    }

    assert!(c.contains("limit_req_zone $binary_remote_addr zone=forge_global:10m rate=20r/s;"), "{c}");
    assert!(!c.contains("\nlimit_req "));
}
