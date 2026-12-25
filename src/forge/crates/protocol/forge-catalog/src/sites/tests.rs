use super::*;

fn site() -> SiteSpec {
    serde_json::from_value(serde_json::json!({
        "name": "shop",
        "domains": ["shop.example.com", "www.shop.example.com"],
        "upstreams": ["10.0.0.11:8000"],
        "standby": ["10.0.0.12:8000"],
        "rate_limit": 10,
        "custom": "location /static/ { proxy_pass http://10.0.0.13:8080; }",
    }))
    .unwrap()
}

#[test]
fn acme_challenges_fall_back_to_peer_edges() {
    let s = SiteSpec {
        tls: Tls::Acme,
        acme_email: "ops@example.com".into(),
        acme_peers: vec!["10.64.0.17".into(), "10.64.0.18:8080".into()],
        ..site()
    };
    s.validate().unwrap();
    let c = s.render(false);
    assert!(c.contains("try_files $uri @forge_shop_acme;"));
    assert!(c.contains("upstream forge_shop_acme {\n    server 10.64.0.17:80;\n    server 10.64.0.18:8080;\n}"));
    assert!(c.contains("if ($http_x_forge_acme_hop)"));
    let solo = SiteSpec { acme_peers: vec![], ..s.clone() };
    assert!(!solo.render(false).contains("_acme"));
    let bad = SiteSpec { acme_peers: vec!["x; evil".into()], ..s };
    assert!(bad.validate().is_err());
}

#[test]
fn uploaded_certificates_use_forge_paths_and_hide_the_key() {
    let mut s = SiteSpec { tls: Tls::Uploaded, ..site() };
    assert!(s.validate().is_err(), "needs a certificate id");
    s.cert_id = "c1".into();
    s.validate().unwrap();
    let c = s.render(true);
    assert!(c.contains("ssl_certificate /etc/nginx/forge/tls/shop.crt;"));
    assert!(c.contains("ssl_certificate_key /etc/nginx/forge/tls/shop.key;"));
    s.material = Some(CertMaterial {
        chain_pem: "-----BEGIN CERTIFICATE-----".into(),
        key_pem: "-----BEGIN PRIVATE KEY----- secret".into(),
    });
    s.validate().unwrap();
    assert!(!format!("{s:?}").contains("secret"));
    let off = SiteSpec { tls: Tls::Off, ..s };
    assert!(off.validate().is_err(), "material only with an uploaded certificate");
}

#[test]
fn weights_render_and_are_checked() {
    let mut s = site();
    s.upstreams = vec!["10.0.0.11:21000".into(), "10.0.0.11:21001".into()];
    s.weights = std::collections::BTreeMap::from([("10.0.0.11:21000".into(), 10), ("10.0.0.11:21001".into(), 100)]);
    s.validate().unwrap();
    let c = s.render(false);
    assert!(c.contains("server 10.0.0.11:21000 weight=10 max_fails=3"), "{c}");
    assert!(c.contains("server 10.0.0.11:21001 weight=100 max_fails=3"), "Nginx counts no weight as 1: {c}");
    s.weights.insert("10.9.9.9:1".into(), 5);
    assert!(s.validate().is_err(), "a weight for an upstream that is not there");
    s.weights = std::collections::BTreeMap::from([("10.0.0.11:21000".into(), 0)]);
    assert!(s.validate().is_err());

    // An agent that does not know weights still reads a site without them.
    assert!(!serde_json::to_string(&site()).unwrap().contains("weights"));
}

#[test]
fn renders_upstreams_with_standby_and_custom_include() {
    let s = site();
    s.validate().unwrap();
    let c = s.render(false);
    assert!(c.contains("upstream forge_shop {"));
    assert!(c.contains("server 10.0.0.12:8000 backup;"));
    assert!(c.contains("server_name shop.example.com www.shop.example.com;"));
    assert!(c.contains("include /etc/nginx/forge/custom/shop.conf;"));
    assert!(c.contains("limit_req zone=forge_shop_rl"));
    assert!(!c.contains("listen 443"));
    assert!(!c.contains("$forge_connection_upgrade"));
    let t = SiteSpec { tls: Tls::Acme, acme_email: "ops@example.com".into(), ..s };
    t.validate().unwrap();
    let tc = t.render(true);
    assert!(
        tc.contains("listen 443 ssl http2;") && tc.contains("/etc/letsencrypt/live/shop.example.com/fullchain.pem")
    );
    assert!(tc.contains("return 301 https://"));
}

/// The TLS server must load on the distro Nginx the App Store installs
/// (1.18 to 1.24), where `http2 on;` is an unknown directive.
#[test]
fn tls_server_uses_portable_http2_form() {
    let tc = SiteSpec { tls: Tls::Uploaded, cert_id: "c1".into(), ..site() }.render(true);
    assert!(tc.contains("    listen 443 ssl http2;\n    listen [::]:443 ssl http2;\n"));
    assert!(!tc.contains("http2 on"));
    assert!(tc.contains("proxy_set_header X-Forwarded-Host $host;"));
}

/// Golden render (F-12): every site writes the Forge traffic log in its
/// own `server` blocks with a per-site `log_format`, so edge-based sites
/// (no cluster profile) are observable and a profile's `forge_traffic`
/// format is never defined twice (nginx refuses duplicate names).
#[test]
fn golden_http_site_with_traffic_log() {
    let s = SiteSpec { standby: vec![], rate_limit: 0, custom: String::new(), ..site() };
    s.validate().unwrap();
    let expected = "# Managed by Orbyn Forge — endpoint `shop`. Forge rewrites this file on every apply; put your own directives in /etc/nginx/forge/custom/shop.conf.\n\
map $http_upgrade $forge_shop_upgrade {\n    default upgrade;\n    ''      close;\n}\n\
log_format forge_shop_traffic '$msec $server_name $upstream_addr $request_length $bytes_sent $upstream_bytes_sent $upstream_bytes_received us=$upstream_status rt=$upstream_response_time';\n\
upstream forge_shop {\n    server 10.0.0.11:8000 max_fails=3 fail_timeout=10s;\n    keepalive 16;\n}\n\n\
server {\n    listen 80;\n    listen [::]:80;\n    server_name shop.example.com www.shop.example.com;\n\
\x20   access_log /var/log/nginx/forge-traffic.log forge_shop_traffic;\n\
\x20   access_log /var/log/nginx/forge/shop.access.log combined;\n\
\x20   error_log /var/log/nginx/forge/shop.error.log;\n\
\x20   location ^~ /.well-known/acme-challenge/ {\n        root /var/www/forge-acme;\n    }\n\
\x20   client_max_body_size 25m;\n    include /etc/nginx/forge/custom/shop.conf;\n\
\x20   location / {\n        proxy_pass http://forge_shop;\n        proxy_http_version 1.1;\n\
\x20       proxy_set_header Upgrade $http_upgrade;\n        proxy_set_header Connection $forge_shop_upgrade;\n\
\x20       proxy_set_header Host $host;\n        proxy_set_header X-Real-IP $remote_addr;\n\
\x20       proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n        proxy_set_header X-Forwarded-Proto $scheme;\n\
\x20       proxy_set_header X-Forwarded-Host $host;\n\
\x20       proxy_read_timeout 300s;\n        proxy_connect_timeout 5s;\n\
\x20       proxy_next_upstream error timeout http_502 http_503 http_504;\n    }\n}\n";
    assert_eq!(s.render(false), expected);
}

#[test]
fn traffic_log_in_every_server_block_and_never_the_profile_format() {
    let s = SiteSpec { tls: Tls::Acme, acme_email: "ops@example.com".into(), ..site() };
    let c = s.render(true);

    // One definition, used by the HTTP and the HTTPS server.
    assert_eq!(c.matches("log_format forge_shop_traffic ").count(), 1);
    assert_eq!(c.matches("access_log /var/log/nginx/forge-traffic.log forge_shop_traffic;").count(), 2);

    // The profile's global config owns `forge_traffic`: never redefined here.
    assert!(!c.contains("log_format forge_traffic "));

    // Every log_format name in the file is unique (nginx -t would refuse).
    let names: Vec<&str> =
        c.lines().filter_map(|l| l.strip_prefix("log_format ")).filter_map(|l| l.split(' ').next()).collect();
    let mut dedup = names.clone();
    dedup.dedup();
    assert_eq!(names, dedup);

    // Formats sit at http level (before the first server block).
    assert!(c.find("log_format").unwrap() < c.find("server {").unwrap());
}

/// Lab finding: a SignalR site logged each user's JWT from
/// `?access_token=` on every edge. `masked` hides known secret keys,
/// `off` keeps the path only; `full` stays the default.
#[test]
fn access_logs_can_mask_or_drop_the_query() {
    let full = site().render(false);
    assert!(full.contains("access_log /var/log/nginx/forge/shop.access.log combined;"));
    assert!(!full.contains("map $args"));

    let masked =
        SiteSpec { access_log_query: QueryLogging::Masked, access_log_mask_keys: vec!["sess.id".into()], ..site() };
    masked.validate().unwrap();
    let c = masked.render(false);
    assert!(
        c.contains(
            "map $args $forge_shop_q0 {\n    \"~*^(?<a>(?:.*?&)??access_token=)(?![*]{3}(?:&|$))[^&]*(?<b>.*)$\" \"${a}***${b}\";"
        ),
        "{c}"
    );
    assert!(c.contains("(?:.*?&)??sess[.]id="), "extra keys are masked, dots escaped: {c}");
    assert!(c.contains("access_log /var/log/nginx/forge/shop.access.log forge_shop_combined;"));
    assert!(c.contains("$request_method $uri$is_args$forge_shop_q35 $server_protocol"), "{c}");
    assert!(c.find("map $args").unwrap() < c.find("server {").unwrap(), "maps sit at http level");

    let off = SiteSpec { access_log_query: QueryLogging::Off, access_log: "json".into(), ..site() };
    let c = off.render(false);
    assert!(c.contains("\"request\":\"$request_method $uri $server_protocol\""), "{c}");
    assert!(c.contains("\"rt\":$request_time"), "other fields keep their variables: {c}");

    let bad = SiteSpec { access_log_query: QueryLogging::Masked, access_log_mask_keys: vec!["a;b".into()], ..site() };
    assert!(bad.validate().is_err());
    assert!(serde_json::to_value(site()).unwrap().get("access_log_query").is_none(), "full is not serialized");
}

#[test]
fn main_access_log_follows_the_profile_format() {
    let json = SiteSpec { access_log: "json".into(), ..site() };
    json.validate().unwrap();
    let c = json.render(false);
    assert!(c.contains("log_format forge_shop_json escape=json '{"));
    assert!(c.contains("access_log /var/log/nginx/forge/shop.access.log forge_shop_json;"));
    let off = SiteSpec { access_log: "off".into(), ..site() };
    let c = off.render(false);
    assert!(!c.contains("/var/log/nginx/forge/shop.access.log"));
    assert!(c.contains("forge-traffic.log forge_shop_traffic;"), "the traffic log stays on");
    assert!(SiteSpec { access_log: "x; evil".into(), ..site() }.validate().is_err());

    // Old stored specs (no field) still deserialize; empty is not serialized.
    let v = serde_json::to_value(site()).unwrap();
    assert!(v.get("access_log").is_none());
}

#[test]
fn custom_blocks_refuse_file_process_and_code_directives() {
    for bad in [
        "log_format x '$http_x';\naccess_log /etc/cron.d/x x;",
        "access_log /etc/cron.d/x;",
        "error_log /root/x;",
        "location /a { alias /etc/; }",
        "root /;",
        "include /etc/shadow;",
        "\"access_log\" /etc/cron.d/x;",
        "'alias' /etc/;",
        "acc\\ess_log /x;\nalias /etc/;",
        "set_by_lua $x 'os.execute(1)';",
        "rewrite_by_lua_block { os.execute('id') }",
        "content_by_lua_file /tmp/x.lua;",
        "js_import /tmp/x.js;",
        "perl_modules /tmp;",
        "load_module /tmp/x.so;",
        "client_body_temp_path /etc/cron.d;",
        "proxy_cache_path /etc/x keys_zone=a:1m;",
        "ssl_certificate_key /etc/ssh/ssh_host_ed25519_key;",
        "proxy_ssl_trusted_certificate /etc/shadow;",
        "auth_basic_user_file /etc/shadow;",
        "ssl_password_file /etc/shadow;",
        "pid /etc/x;",
        "user root;",
        "env LD_PRELOAD=/tmp/x.so;",
        "worker_processes 1;",
        "dav_methods PUT;",
        "proxy_store on;",
        "location / { proxy_pass http://unix:/var/run/docker.sock:; }",
        "# comment\nadd_header X 1;\nlocation / {\n  root /etc;\n}",
        "add_header X \"a\\\"; root /etc;\";\nroot /;",
        "add_header X 1",
        "location / {",
        "}",
        "map $uri $x { default 0; include /etc/shadow; }",
        "some_module_directive on;",
        "location / { autoindex on; }",
        "location / { try_files $uri =404; }",
    ] {
        assert!(check_custom_block(bad).is_err(), "{bad}");
    }

    for ok in [
        "",
        "# just a comment",
        "add_header X-Test 1;",
        "location /api/ { proxy_pass http://10.0.0.5:8000; proxy_set_header X-A \"b;c\"; }",
        "add_header X-Q 'root /etc;';",
        "set $x ${host}; return 301 https://$host$request_uri;",
        "proxy_cookie_path / /app;\nclient_body_buffer_size 1m;",
        "if ($request_method = POST) { return 405; }",
        "map $uri $legacy { default 0; ~^/old/ 1; \"\" 0; }",
        "upstream b { least_conn; server 10.0.0.7:80 max_fails=2; keepalive 8; }",
    ] {
        check_custom_block(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
}

#[test]
fn rejects_bad_input() {
    let mut s = site();
    s.domains = vec!["bad domain".into()];
    assert!(s.validate().is_err());
    let mut s = site();
    s.upstreams = vec!["10.0.0.1; evil".into()];
    assert!(s.validate().is_err());
    let mut s = site();
    s.custom = "load_module /tmp/x.so;".into();
    assert!(s.validate().is_err());
    let mut s = site();
    s.tls = Tls::Acme;
    assert!(s.validate().is_err(), "email required");
}

fn spec(v: serde_json::Value) -> SiteSpec {
    let mut base = serde_json::json!({ "name": "shop", "domains": ["shop.example.com", "www.shop.example.com"] });
    if let (Some(b), Some(o)) = (base.as_object_mut(), v.as_object()) {
        for (k, x) in o {
            b.insert(k.clone(), x.clone());
        }
    }

    let s: SiteSpec = serde_json::from_value(base).unwrap();
    s.validate().unwrap_or_else(|e| panic!("{e}"));

    s
}

fn hash() -> String {
    format!("$6$saltsalt${}", "a".repeat(86))
}

/// Old rows (no kind, rules or features) read as a proxy and serialize
/// without any of the new fields, so older agents still accept them.
#[test]
fn old_rows_default_to_a_proxy_and_round_trip() {
    let s = spec(serde_json::json!({ "upstreams": ["10.0.0.11:8000"] }));
    assert_eq!(s.kind, RuleKind::Proxy);
    let v = serde_json::to_value(&s).unwrap();

    for k in ["kind", "rules", "cache", "gzip", "access", "redirects", "http_port", "https_port", "hsts", "proxy"] {
        assert!(v.get(k).is_none(), "{k} serialized");
    }
}

#[test]
fn golden_redirect_endpoint() {
    let s = spec(serde_json::json!({ "kind": "redirect", "redirect": { "to": "https://example.com/", "code": 308 } }));
    let c = s.render(false);
    assert!(c.contains("    location / {\n        return 308 https://example.com$request_uri;\n    }\n"), "{c}");
    assert!(!c.contains("upstream forge_shop "), "no upstream for a redirect");
    let no_path = spec(
        serde_json::json!({ "kind": "redirect", "redirect": { "to": "https://example.com/x", "keep_path": false } }),
    );
    assert!(no_path.render(false).contains("return 301 https://example.com/x;"));

    for bad in ["javascript:alert(1)", "https://x.com/$host", "https://x.com/a;b"] {
        let mut s = s.clone();
        s.redirect = Some(RedirectTo { to: bad.into(), code: 301, keep_path: true });
        assert!(s.validate().is_err(), "{bad}");
    }

    let mut s2 = s.clone();
    s2.redirect = Some(RedirectTo { to: "https://example.com".into(), code: 200, keep_path: true });
    assert!(s2.validate().is_err(), "code");
}

#[test]
fn golden_static_endpoint() {
    let s = spec(serde_json::json!({ "kind": "static", "static_root": { "root": "/srv/www/shop", "spa": true } }));
    assert_eq!(s.static_roots(), vec!["/srv/www/shop"]);
    let c = s.render(false);
    assert!(
        c.contains("    location / {\n        root /srv/www/shop;\n        index index.html;\n        disable_symlinks if_not_owner from=$document_root;\n        if ($uri ~ \"/\\.\") {\n            return 404;\n        }\n        try_files $uri $uri/ /index.html;\n    }\n"),
        "{c}"
    );
    let plain = spec(serde_json::json!({ "kind": "static", "static_root": { "root": "/srv/www/shop" } }));
    assert!(plain.render(false).contains("try_files $uri $uri/ =404;"));
    let mut bad = plain.clone();
    bad.static_root = Some(StaticRoot { root: "/srv/../etc".into(), index: "index.html".into(), spa: false });
    assert!(bad.validate().is_err());
    bad.static_root = Some(StaticRoot { root: "/srv/x".into(), index: "../x".into(), spa: false });
    assert!(bad.validate().is_err());
}

/// Found on the lab: three rules with the same target wrote three
/// identical upstream blocks.
#[test]
fn rules_with_the_same_target_share_one_upstream() {
    let s = spec(serde_json::json!({
        "upstreams": ["192.0.2.11:8000"],
        "rules": [
            { "path": "/a/", "kind": "proxy", "upstreams": ["192.0.2.21:9000"] },
            { "path": "/b/", "kind": "proxy", "upstreams": ["192.0.2.21:9000"] },
            { "path": "/c/", "kind": "proxy", "upstreams": ["192.0.2.22:9000"] },
        ],
    }));
    let c = s.render(false);

    assert_eq!(c.matches("upstream forge_shop_r").count(), 2, "{c}");
    assert!(c.contains("upstream forge_shop_r1 ") && c.contains("upstream forge_shop_r3 "), "{c}");
    assert_eq!(c.matches("proxy_pass http://forge_shop_r1").count(), 2, "{c}");
}

#[test]
fn golden_path_rules() {
    let s = spec(serde_json::json!({
        "upstreams": ["10.0.0.11:8000"],
        "rules": [
            { "path": "/api/", "kind": "balancer", "upstreams": ["10.0.0.21:9000", "10.0.0.22:9000"], "balance": "least_conn",
              "websockets": false, "proxy": { "strip_prefix": true, "preserve_host": false, "buffering": false, "read_timeout_s": 30 } },
            { "path": "/health", "match_kind": "exact", "kind": "redirect", "redirect": { "to": "https://status.example.com" } },
            { "path": "\\.(png|jpg)$", "match_kind": "regex", "kind": "static", "static_root": { "root": "/srv/img" } },
        ],
    }));
    let c = s.render(false);
    assert!(
        c.contains(
            "upstream forge_shop_r1 {\n    least_conn;\n    server 10.0.0.21:9000 max_fails=3 fail_timeout=10s;\n"
        ),
        "{c}"
    );
    assert!(c.contains("    location /api/ {\n        proxy_pass http://forge_shop_r1/;\n        proxy_http_version 1.1;\n        proxy_set_header Host $proxy_host;\n"), "{c}");
    assert!(c.contains("        proxy_read_timeout 30s;\n") && c.contains("        proxy_buffering off;\n"));
    assert!(
        c.contains("    location = /health {\n        return 301 https://status.example.com$request_uri;\n    }\n")
    );
    assert!(c.contains("    location ~ \"\\.(png|jpg)$\" {\n        root /srv/img;\n"));

    // Rules come before the default route.
    assert!(c.find("location /api/").unwrap() < c.find("location / {").unwrap());
    assert_eq!(s.static_roots(), vec!["/srv/img"]);

    // A rule for `/`, a strip on an exact rule and duplicate rules are refused.
    let mut bad = s.clone();
    bad.rules[0].path = "/".into();
    assert!(bad.validate().is_err());
    let mut bad = s.clone();
    bad.rules[0].proxy.strip_prefix = true;
    bad.rules[0].match_kind = MatchKind::Exact;
    assert!(bad.validate().is_err());
    let mut bad = s.clone();
    bad.rules.push(bad.rules[0].clone());
    assert!(bad.validate().is_err());
    let mut bad = s;
    bad.rules[2].path = "x\" { root /;".into();
    assert!(bad.validate().is_err());
}

#[test]
fn golden_cache_and_gzip() {
    let s = spec(serde_json::json!({
        "upstreams": ["10.0.0.11:8000"],
        "cache": { "extensions": ["css", "js"], "ttl_minutes": 30, "ignore_headers": true, "max_size_mb": 512 },
        "gzip": { "level": 6, "types": ["text/css", "application/json"] },
    }));
    let c = s.render(false);
    assert!(c.contains("proxy_cache_path /var/cache/nginx/forge/shop levels=1:2 keys_zone=forge_shop_cache:10m max_size=512m inactive=30m use_temp_path=off;\n"), "{c}");
    assert!(c.contains("map $uri $forge_shop_nocache {\n    default 1;\n    \"~*\\.(css|js)$\" 0;\n}\n"));
    assert!(c.contains("        proxy_cache forge_shop_cache;\n        proxy_cache_key \"$scheme$request_method$host$request_uri\";\n        proxy_cache_valid 200 301 302 30m;\n"));
    assert!(c.contains(
        "        proxy_ignore_headers Cache-Control Expires Set-Cookie;\n        proxy_no_cache $forge_shop_nocache;\n"
    ));
    assert!(c.contains("    gzip on;\n    gzip_comp_level 6;\n    gzip_types text/css application/json;\n    gzip_proxied any;\n    gzip_vary on;\n"));
    let mut bad = s.clone();
    bad.cache = Some(CacheSpec { key: "$host; root /".into(), ..s.cache.clone().unwrap() });
    assert!(bad.validate().is_err());
    let mut bad = s.clone();
    bad.gzip = Some(GzipSpec { level: 6, types: vec!["text/css;".into()] });
    assert!(bad.validate().is_err());
}

#[test]
fn golden_access_controls() {
    let s = spec(serde_json::json!({
        "upstreams": ["10.0.0.11:8000"],
        "tls": "acme", "acme_email": "ops@example.com",
        "rate_limit": 5, "rate_burst": 20,
        "access": {
            "deny": ["192.0.2.66"], "allow": ["192.0.2.0/24", "2001:db8::/32"],
            "basic_auth": { "realm": "Staff only", "users": [{ "user": "ops", "hash": hash() }] },
            "hotlink": { "referers": ["partner.example.org"], "extensions": ["png", "jpg"] },
        },
    }));
    let c = s.render(false);
    assert!(
        c.contains("    deny 192.0.2.66;\n    allow 192.0.2.0/24;\n    allow 2001:db8::/32;\n    deny all;\n"),
        "{c}"
    );
    assert!(c.contains("    auth_basic \"Staff only\";\n    auth_basic_user_file /etc/nginx/forge/htpasswd/shop;\n"));
    assert!(c.contains("map $uri $forge_shop_hotlink {\n    default 0;\n    \"~*\\.(png|jpg)$\" 1;\n}\n"));
    assert!(c.contains("    valid_referers none blocked server_names partner.example.org;\n    set $forge_shop_hl \"${forge_shop_hotlink}${invalid_referer}\";\n    if ($forge_shop_hl = 11) {\n        return 403;\n    }\n"));
    assert!(c.contains("limit_req zone=forge_shop_rl burst=20 nodelay;"));

    // Let's Encrypt still reaches the challenge.
    assert!(
        c.contains("    location ^~ /.well-known/acme-challenge/ {\n        allow all;\n        auth_basic off;\n")
    );
    assert_eq!(s.access.htpasswd().unwrap(), format!("ops:{}\n", hash()));

    for bad in [
        serde_json::json!({ "allow": ["all"] }),
        serde_json::json!({ "deny": ["10.0.0.0/40"] }),
        serde_json::json!({ "basic_auth": { "users": [{ "user": "ops" }] } }),
        serde_json::json!({ "basic_auth": { "users": [{ "user": "o:ps", "hash": hash() }] } }),
        serde_json::json!({ "basic_auth": { "realm": "a\"b", "users": [{ "user": "ops", "hash": hash() }] } }),
        serde_json::json!({ "hotlink": { "extensions": [] } }),
        serde_json::json!({ "hotlink": { "extensions": ["png"], "referers": ["~.*"] } }),
    ] {
        let mut s = s.clone();
        s.access = serde_json::from_value(bad.clone()).unwrap();
        assert!(s.validate().is_err(), "{bad}");
    }
}

#[test]
fn golden_tls_options_ports_and_redirects() {
    let s = spec(serde_json::json!({
        "upstreams": ["10.0.0.11:8000"],
        "tls": "uploaded", "cert_id": "c1", "hsts": false, "http_port": 8080, "https_port": 8443,
        "redirects": [
            { "from": "www.shop.example.com", "to": "https://shop.example.com" },
            { "from": "/old", "to": "https://shop.example.com/new", "code": 302 },
        ],
    }));
    let c = s.render(true);
    assert!(c.contains("    listen 8080;\n    listen [::]:8080;\n"));
    assert!(c.contains("    listen 8443 ssl http2;\n"));
    assert!(c.contains("return 301 https://$host:8443$request_uri;"));
    assert!(!c.contains("Strict-Transport-Security"));
    assert!(
        c.contains(
            "    if ($host = www.shop.example.com) {\n        return 301 https://shop.example.com$request_uri;\n    }\n"
        ),
        "{c}"
    );
    assert!(
        c.contains("    location = /old {\n        return 302 https://shop.example.com/new$is_args$args;\n    }\n")
    );
    let mut bad = s.clone();
    bad.redirects[0].from = "other.example.com".into();
    assert!(bad.validate().is_err(), "from must be one of the domains");
    let mut bad = s.clone();
    bad.tls = Tls::Acme;
    bad.acme_email = "ops@example.com".into();
    bad.cert_id.clear();
    assert!(bad.validate().is_err(), "ACME needs port 80");
    let mut bad = s;
    bad.https_port = 8080;
    assert!(bad.validate().is_err());
}

#[test]
fn custom_errors_name_line_and_directive() {
    let e = check_custom_block("add_header X 1;\n\n  root /etc;\n").unwrap_err();
    assert_eq!((e.line, e.directive.as_deref()), (3, Some("root")));
    assert_eq!(e.to_string(), "line 3: `root` is not allowed here (see the list of supported directives)");
    let e = check_custom_block("add_header X 1;\nlocation / {\n").unwrap_err();
    assert!(e.directive.is_none());
    let e = check_custom_block("a 1;\nproxy_pass http://unix:/x;").unwrap_err();
    assert_eq!(e.line, 2);
}

#[test]
fn custom_config_may_point_only_at_its_own_managed_files() {
    let s = spec(serde_json::json!({ "upstreams": ["10.0.0.11:8000"] }));
    let with = |custom: &str| SiteSpec { custom: custom.into(), ..s.clone() };

    for ok in [
        "auth_basic \"x\";\nauth_basic_user_file /etc/nginx/forge/htpasswd/shop;",
        "location /x/ { access_log /var/log/nginx/forge/shop.access.log combined; }",
        "error_log /var/log/nginx/forge/shop.error.log warn;",
        "location /c/ { proxy_cache forge_shop_cache; proxy_cache_valid 200 5m; }",
    ] {
        with(ok).validate().unwrap_or_else(|e| panic!("{ok}: {e}"));
    }

    for bad in [
        "auth_basic_user_file /etc/shadow;",
        "auth_basic_user_file /etc/nginx/forge/htpasswd/other;",
        "access_log /var/log/nginx/forge/other.access.log;",
        "access_log /var/log/nginx/forge/shop.access.log other_format;",
        "error_log /etc/cron.d/x;",
        "proxy_cache_path /etc/x keys_zone=a:1m;",
    ] {
        assert!(with(bad).validate().is_err(), "{bad}");
    }

    // The profile's global block knows no endpoint files.
    assert!(check_custom_block("auth_basic_user_file /etc/nginx/forge/htpasswd/shop;").is_err());
}
