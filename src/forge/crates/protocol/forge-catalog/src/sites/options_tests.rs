use super::*;

fn site(extra: serde_json::Value) -> SiteSpec {
    let mut v = serde_json::json!({
        "name": "shop", "domains": ["shop.example.com"], "upstreams": ["192.0.2.10:8080"],
        "tls": "acme", "acme_email": "ops@example.com",
    });
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let s: SiteSpec = serde_json::from_value(v).unwrap();

    s.validate().unwrap();

    s
}

fn refused(extra: serde_json::Value) -> String {
    let mut s = site(serde_json::json!({}));
    let mut v = serde_json::to_value(&s).unwrap();
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    s = serde_json::from_value(v).unwrap();

    s.validate().unwrap_err()
}

/// An older agent refuses a field it does not know, so none may be sent.
#[test]
fn an_endpoint_without_new_options_does_not_mention_them() {
    let s = site(
        serde_json::json!({ "proxy": { "read_timeout_s": 10 }, "rules": [{ "path": "/api/", "upstreams": ["192.0.2.11:80"] }] }),
    );
    assert!(!s.uses_new_options());
    let text = serde_json::to_string(&s).unwrap();

    for field in [
        "request_buffering",
        "send_timeout_s",
        "default_site",
        "ignore_invalid",
        "headers",
        "maintenance",
        "unavailable",
        "\"access\"",
        "rate_burst",
    ] {
        assert!(!text.contains(field), "{field}: {text}");
    }

    for new in [
        serde_json::json!({ "proxy": { "request_buffering": false } }),
        serde_json::json!({ "default_site": true }),
        serde_json::json!({ "headers": { "nosniff": true } }),
        serde_json::json!({ "maintenance": true }),
        serde_json::json!({ "rules": [{ "path": "/api/", "upstreams": ["192.0.2.11:80"], "rate_limit": 0 }] }),
    ] {
        assert!(site(new.clone()).uses_new_options(), "{new}");
    }
}

#[test]
fn object_storage_gets_large_uploads_and_unusual_headers_through() {
    let s = site(serde_json::json!({
        "proxy": { "request_buffering": false, "send_timeout_s": 600 }, "ignore_invalid_headers": false,
    }));
    let c = s.render(true);
    assert!(c.contains("        proxy_request_buffering off;\n        proxy_send_timeout 600s;\n"), "{c}");
    assert_eq!(c.matches("    ignore_invalid_headers off;\n").count(), 1);

    let own = site(serde_json::json!({ "ignore_invalid_headers": false, "custom": "ignore_invalid_headers off;" }));
    assert!(!own.render(true).contains("ignore_invalid_headers"), "the custom file has it");
}

#[test]
fn security_headers_replace_those_of_the_app() {
    let s = site(serde_json::json!({ "headers": {
        "nosniff": true, "frame": "same_origin", "referrer": "strict-origin", "csp": "default-src 'self'",
    } }));
    let c = s.render(true);

    for (name, value) in [
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "SAMEORIGIN"),
        ("Referrer-Policy", "strict-origin"),
        ("Content-Security-Policy", "default-src 'self'"),
        ("Strict-Transport-Security", "max-age=31536000"),
    ] {
        let lines = format!("    proxy_hide_header {name};\n    add_header {name} \"{value}\" always;\n");
        assert_eq!(c.matches(&lines).count(), 1, "{name}: {c}");
    }

    for bad in ["a\"b", "a\nb", "$x", "a\\"] {
        assert!(refused(serde_json::json!({ "headers": { "csp": bad } })).contains("one line"), "{bad}");
    }
}

#[test]
fn a_path_can_have_its_own_addresses_and_rate() {
    let s = site(serde_json::json!({
        "access": { "allow": ["192.0.2.0/24"] }, "rate_limit": 5,
        "rules": [
            { "path": "/hooks/", "upstreams": ["192.0.2.10:8080"], "access": {}, "rate_limit": 50, "rate_burst": 60 },
            { "path": "/admin/", "upstreams": ["192.0.2.10:8080"], "access": { "allow": ["198.51.100.7"], "deny": ["198.51.100.8"] }, "rate_limit": 0 },
            { "path": "/api/", "upstreams": ["192.0.2.10:8080"] },
        ],
    }));
    let c = s.render(true);
    assert!(c.contains("limit_req_zone $binary_remote_addr zone=forge_shop_r1_rl:10m rate=50r/s;\n"), "{c}");
    assert!(
        c.contains(
            "location /hooks/ {\n        allow all;\n        limit_req zone=forge_shop_r1_rl burst=60 nodelay;\n"
        ),
        "{c}"
    );
    assert!(c.contains("location ^~ /admin/ {\n        deny 198.51.100.8;\n        allow 198.51.100.7;\n        deny all;\n        proxy_pass"), "{c}");
    assert!(c.contains("location /api/ {\n        limit_req zone=forge_shop_rl burst=10 nodelay;\n"), "{c}");

    let to = serde_json::json!({ "to": "https://example.com" });
    let rule = serde_json::json!({ "rules": [{ "path": "/old/", "kind": "redirect", "redirect": to, "access": {} }] });
    assert!(refused(rule).contains("a redirect cannot"));

    let mut private = s;
    private.rules[0].access = Some(PathAccess { allow: vec!["private".into()], deny: vec![] });
    private.expand_private();
    assert_eq!(private.rules[0].access.as_ref().unwrap().allow.len(), PRIVATE_RANGES.len());
}

/// Nginx serves a matching regex before a prefix, unless that has `^~`.
#[test]
fn a_regex_rule_cannot_get_around_the_addresses_of_a_path() {
    let c = site(serde_json::json!({
        "rules": [
            { "path": "\\.php$", "match_kind": "regex", "upstreams": ["192.0.2.10:8081"] },
            { "path": "/admin/", "upstreams": ["192.0.2.10:8080"], "access": { "allow": ["198.51.100.7"] } },
            { "path": "/intern/", "upstreams": ["192.0.2.10:8080"], "access": { "deny": ["198.51.100.7"] } },
            { "path": "/exact", "match_kind": "exact", "upstreams": ["192.0.2.10:8080"], "access": { "allow": ["198.51.100.7"] } },
            { "path": "/open/", "upstreams": ["192.0.2.10:8080"], "access": {} },
        ],
    }))
    .render(true);

    for open in ["location ^~ /admin/ {", "location ^~ /intern/ {", "location = /exact {", "location /open/ {"] {
        assert!(c.contains(open), "{open}: {c}");
    }
}

#[test]
fn refusing_some_addresses_never_opens_a_path_of_a_closed_endpoint() {
    let spec = |access: serde_json::Value| {
        serde_json::json!({
            "access": { "allow": ["192.0.2.0/24"] },
            "rules": [{ "path": "/hooks/", "upstreams": ["192.0.2.10:8080"], "access": access }],
        })
    };
    let e = refused(spec(serde_json::json!({ "deny": ["198.51.100.8"] })));
    assert!(e.contains("`/hooks/`") && e.contains("Allow only"), "{e}");

    // Said on purpose.
    site(spec(serde_json::json!({ "deny": ["198.51.100.8"], "allow": ["0.0.0.0/0", "::/0"] }))).validate().unwrap();
    site(spec(serde_json::json!({}))).validate().unwrap();
}

#[test]
fn maintenance_answers_everything_with_the_page() {
    let s = site(serde_json::json!({
        "maintenance": true, "unavailable": { "title": "Back at <9>", "message": "Sorry" },
        "access": { "allow": ["192.0.2.0/24"] }, "custom": "location /x { return 200; }",
        "rules": [{ "path": "/api/", "upstreams": ["192.0.2.11:80"] }],
    }));
    let c = s.render(true);
    let https = c.rsplit("\nserver {").next().unwrap();
    assert!(https.contains("    location / {\n        return 503;\n    }\n"), "{https}");
    assert!(!https.contains("proxy_pass") && !https.contains("/api/") && !https.contains("include"), "{https}");
    assert!(https.contains("        internal;\n        allow all;\n        auth_basic off;\n"), "{https}");
    assert!(https.contains("alias /etc/nginx/forge/pages/shop.html;"));
    assert!(c.contains("/.well-known/acme-challenge/"), "the certificate still renews");

    let page = s.page().unwrap();
    assert!(page.contains("<h1>Back at &lt;9&gt;</h1><p>Sorry</p>"), "{page}");

    let app = site(serde_json::json!({ "unavailable": { "html": "<b>own</b>" } }));
    assert_eq!(app.page().unwrap(), "<b>own</b>");
    let c = app.render(true);
    assert!(c.contains("error_page 502 503 504 /.forge-unavailable;") && c.contains("limit_req_status 429;"), "{c}");
    assert!(c.contains("proxy_pass http://forge_shop;"));
    assert_eq!(site(serde_json::json!({})).page(), None);
}

#[test]
fn an_endpoint_can_answer_unknown_names() {
    let c = site(serde_json::json!({ "default_site": true })).render(true);
    assert_eq!(c.matches(" default_server;\n").count(), 4, "{c}");
}

#[test]
fn an_allow_line_that_can_never_match_is_named() {
    let with = |custom: &str| {
        site(serde_json::json!({ "access": { "allow": ["192.0.2.0/24"] }, "custom": custom, "hsts": false }))
    };
    let e = with("# partners\nallow 198.51.100.7;").unreachable_access_rule().unwrap();
    assert_eq!((e.line, e.directive.as_deref()), (2, Some("allow")));
    assert!(e.message.contains("`allow 198.51.100.7` has no effect"), "{e}");

    assert_eq!(with("location /hooks { allow all; }").unreachable_access_rule(), None, "a path's own rules work");
    assert_eq!(with("allow 198.51.100.7;").custom_warnings().len(), 1);
    let open = site(serde_json::json!({ "custom": "allow 198.51.100.7;\ndeny all;", "hsts": false }));
    assert!(open.custom_warnings().is_empty(), "no list of the endpoint: the custom one works");

    let headers = site(serde_json::json!({ "custom": "location /x {\n add_header X-A b;\n}" }));
    assert!(headers.custom_warnings()[0].contains("line 2"), "{:?}", headers.custom_warnings());
}

#[test]
fn secrets_in_a_log_are_found_by_key_and_never_shown() {
    let log = "192.0.2.1 - - [x] \"GET /hub?id=1&access_token=abc HTTP/1.1\" 200 5 \"-\" \"x\"\n\
               192.0.2.1 - - [x] \"GET /a?token=*** HTTP/1.1\" 200 5 \"-\" \"x\"\n\
               192.0.2.1 - - [x] \"GET /f?x-amz-signature=1 HTTP/1.1\" 200 5\n\
               {\"request\":\"GET /b?code=1&key=2&password= HTTP/1.1\"}\n";
    assert_eq!(secret_keys_in(log), ["access_token", "X-Amz-Signature"]);
    assert!(secret_keys_in("GET / HTTP/1.1\n").is_empty());
}

/// What Nginx itself says about a full file. Needs Docker, so it only runs
/// when asked for: `cargo nextest run -p forge-catalog --run-ignored all`.
#[test]
#[ignore = "needs Docker and the image nginx:1.27-alpine"]
fn nginx_accepts_every_option_together() {
    use crate::ingress::{CATCH_ALL_CONF, NginxSettings, catch_all, with_profile};
    use std::process::Command;

    let dir = std::env::temp_dir().join(format!("forge-nginx-{}", std::process::id()));
    let root = dir.join("etc");
    std::fs::create_dir_all(root.join("sites")).unwrap();

    for d in ["custom", "htpasswd", "pages"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }

    let common = serde_json::json!({
        "access": { "allow": ["192.0.2.0/24", "127.0.0.1"], "deny": ["192.0.2.9"] }, "rate_limit": 5,
        "headers": { "nosniff": true, "frame": "deny", "referrer": "same-origin", "csp": "default-src 'self'" },
        "proxy": { "request_buffering": false, "send_timeout_s": 5 }, "ignore_invalid_headers": false,
        "access_log_query": "masked", "gzip": { "level": 3 }, "unavailable": {}, "force_https": false,
        "custom": "location /x/ { return 204; }\nkeepalive_timeout 9s;",
        "rules": [{ "path": "/api/", "upstreams": ["127.0.0.1:1"], "access": {}, "rate_limit": 9 }],
    });
    let mut shop = site(common);
    shop.upstreams = vec!["127.0.0.1:1".into()];
    let mut down =
        site(serde_json::json!({ "maintenance": true, "unavailable": { "title": "Closed" }, "force_https": false }));
    down.name = "down".into();
    down.domains = vec!["down.example.com".into()];

    let profile = NginxSettings { rate_limit: 7, real_ip_from: vec!["198.51.100.0/24".into()], ..Default::default() };
    let mut dump = String::new();

    for s in [&shop, &down] {
        let conf = with_profile(&s.render(true), &s.custom, Some(&profile))
            .replace("/etc/letsencrypt/live/shop.example.com", "/tls")
            .replace("/etc/letsencrypt/live/down.example.com", "/tls");
        std::fs::write(root.join(format!("sites/{}.conf", s.name)), &conf).unwrap();
        std::fs::write(root.join(format!("custom/{}.conf", s.name)), s.render_custom()).unwrap();
        std::fs::write(root.join(format!("pages/{}.html", s.name)), s.page().unwrap()).unwrap();
        dump.push_str(&format!("# configuration file {}:\n{conf}\n", s.site_path()));
    }

    let unknown = catch_all(&dump, true).unwrap();
    std::fs::write(root.join("sites").join(CATCH_ALL_CONF.rsplit('/').next().unwrap()), unknown.unwrap()).unwrap();
    std::fs::write(root.join("global.conf"), format!("{}include /etc/nginx/forge/sites/*.conf;\n", profile.render()))
        .unwrap();

    let script = "apk add -q openssl curl >/dev/null 2>&1; mkdir -p /tls /var/log/nginx/forge /var/www/forge-acme; \
        openssl req -x509 -newkey rsa:2048 -nodes -keyout /tls/privkey.pem -out /tls/fullchain.pem -days 2 -subj /CN=x 2>/dev/null; \
        rm /etc/nginx/conf.d/default.conf; cp /etc/nginx/forge/global.conf /etc/nginx/conf.d/; nginx -t 2>&1 || exit 1; nginx; sleep 1; \
        ask() { curl -sk -o /tmp/b -w \"$1 %{http_code}\\n\" -H \"Host: $2\" \"http://127.0.0.1$3\"; }; \
        ask health forge-health /; ask unknown nobody.example.com /; ask app shop.example.com /; grep -c 'right back' /tmp/b; \
        ask down down.example.com /any; grep -c Closed /tmp/b; ask custom shop.example.com /x/; \
        ask page shop.example.com /.forge-unavailable; \
        curl -sk --resolve nobody.example.com:443:127.0.0.1 https://nobody.example.com/ -o /dev/null -w 'tls %{http_code}\\n'; \
        curl -skI --resolve down.example.com:443:127.0.0.1 https://down.example.com/ | grep -ic strict-transport";
    let out = Command::new("docker")
        .args([
            "run",
            "--rm",
            "-v",
            &format!("{}:/etc/nginx/forge:ro", root.display()),
            "nginx:1.27-alpine",
            "sh",
            "-c",
            script,
        ])
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    std::fs::remove_dir_all(&dir).unwrap();

    for line in [
        "test is successful",
        "health 204",
        "unknown 000",
        "app 502\n2\n",
        "down 503\n2\n",
        "custom 204",
        "page 404",
        "tls 000\n1\n",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
}
