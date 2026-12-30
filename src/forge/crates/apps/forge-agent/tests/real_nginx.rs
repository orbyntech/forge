//! What applying sites and an ingress profile does to a real Debian Nginx
//! that also serves a site of somebody else (D-355). It rewrites
//! `/etc/nginx`, so it runs only in a throwaway container with `nginx`,
//! `openssl`, `curl` and `procps`:
//!
//! ```sh
//! docker run --rm -e FORGE_THROWAWAY_NGINX=1 -v <test-binary>:/t:ro <image> /t --ignored
//! ```
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, reason = "a test helper stops the test")]

use std::process::Command;
use std::time::Duration;

use forge_agent::fabric::ingress::run_op;
use forge_agent::fabric::sites::site_action;
use forge_catalog::SiteSpec;
use forge_catalog::ingress::IngressOp;
use serde_json::{Value, json};

/// Signs whatever it is asked for, or refuses while `/tmp/refuse` exists.
const CERTBOT: &str = r#"#!/bin/sh
name=; names=
while [ $# -gt 0 ]; do
  case "$1" in --cert-name) name=$2; shift;; -d) names="$names,DNS:$2"; shift;; esac
  shift
done
if [ -e /tmp/refuse ]; then
  printf '  Domain: %s\n  Type:   dns\n  Detail: no valid A records found\n' "$(cat /tmp/refuse)" >&2
  exit 1
fi
dir=/etc/letsencrypt/live/$name; mkdir -p "$dir"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 90 -subj "/CN=$name" \
  -addext "subjectAltName=${names#,}" -keyout "$dir/privkey.pem" -out "$dir/fullchain.pem" 2>/dev/null
"#;

/// The app behind the site.
const APP: &str = "server { listen 8000; location / { return 200 from-the-app; } }\n";

/// A site Forge does not manage.
const OTHERS: &str = "\
server {
    listen 80;
    listen 443 ssl;
    server_name other.example.com;
    ssl_certificate /etc/ssl/other.crt;
    ssl_certificate_key /etc/ssl/other.key;
    add_header X-Other yes;
    location / { return 200 from-another; }
}
";

fn sh(script: &str) -> (bool, String) {
    let out = Command::new("sh").args(["-c", script]).output().unwrap();

    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The status line, headers and body for `url`; `None` when Nginx hangs up.
/// A reload takes effect a moment later, so `want` is asked for until it holds.
fn get(name: &str, url: &str, want: impl Fn(Option<&str>) -> bool) -> Option<String> {
    // HTTP/2 is on for a port as soon as one site on it has it.
    let to = format!("--http1.1 --connect-to ::127.0.0.1: -H 'Host: {name}' {url}");
    let mut last = None;

    for _ in 0..50 {
        let (ok, text) = sh(&format!(
            "curl -sk -m 5 -i {to} | grep -viE '^(date|connection):'; test -n \"$(curl -sk -m 5 -i {to})\""
        ));
        last = ok.then_some(text);

        if want(last.as_deref()) {
            return last;
        }

        std::thread::sleep(Duration::from_millis(100));
    }

    panic!("{name} {url}: {last:?}");
}

fn has<'a>(text: &'a str) -> impl Fn(Option<&str>) -> bool + 'a {
    move |got| got.is_some_and(|g| g.contains(text))
}

fn site(extra: Value) -> SiteSpec {
    let mut v = json!({
        "name": "shop", "domains": ["shop.example.com"], "upstreams": ["127.0.0.1:8000"],
        "tls": "acme", "acme_email": "ops@example.com", "access_log_query": "full",
    });

    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }

    serde_json::from_value(v).unwrap()
}

fn profile(op: Value) -> IngressOp {
    serde_json::from_value(op).unwrap()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[tokio::test]
#[ignore = "rewrites /etc/nginx: run it in a throwaway container"]
async fn an_edge_keeps_what_is_not_forges() {
    assert!(std::env::var("FORGE_THROWAWAY_NGINX").is_ok(), "only in a throwaway container");
    std::fs::write("/usr/bin/certbot", CERTBOT).unwrap();
    std::fs::write("/etc/nginx/conf.d/app.conf", APP).unwrap();
    std::fs::write("/etc/nginx/sites-available/others", OTHERS).unwrap();
    let (ok, _) = sh("chmod +x /usr/bin/certbot && mkdir -p /etc/nginx/forge/sites && \
        sed -i 's|^\\(\\s*\\)include /etc/nginx/sites-enabled/\\*;|&\\n\\1include /etc/nginx/forge/sites/*.conf;|' /etc/nginx/nginx.conf && ln -s ../sites-available/others /etc/nginx/sites-enabled/others && \
        openssl req -x509 -newkey rsa:2048 -nodes -days 9 -subj /CN=other.example.com -keyout /etc/ssl/other.key -out /etc/ssl/other.crt 2>/dev/null && nginx");
    assert!(ok);
    let main = read("/etc/nginx/nginx.conf");
    let other = || get("other.example.com", "https://other.example.com/", has("from-another"));
    let before = other();

    // The first certificate. The node's own default for HTTP stays.
    let r = site_action("apply", &site(json!({}))).await.unwrap();
    assert_eq!((&r["warnings"], &r["certificate"]["uncovered"]), (&json!([]), &json!([])), "{r}");
    get("shop.example.com", "https://shop.example.com/", has("from-the-app"));
    get("nobody.example.com", "http://nobody.example.com/", has("Welcome to nginx"));

    // Nginx reads the other site before Forge's, so that one answers unknown
    // names over HTTPS, as it did before.
    get("nobody.example.com", "https://nobody.example.com/", has("from-another"));
    assert_eq!(other(), before);

    // A profile changes Forge's site only.
    let nginx = json!({ "worker_connections": 2000, "hsts": true, "keepalive_timeout_s": 7, "rate_limit": 500 });
    let r = run_op(&profile(json!({ "op": "apply", "nginx": nginx }))).await.unwrap();
    assert_eq!(r["warnings"], json!([]), "{r}");
    assert!(sh("nginx -T 2>/dev/null").1.contains("worker_connections 2000;"));
    get("shop.example.com", "https://shop.example.com/", has("Strict-Transport-Security"));
    assert_eq!(other(), before);
    let s = run_op(&profile(json!({ "op": "status", "vips": [] }))).await.unwrap();
    assert_eq!((&s["outdated"], &s["other_sites"]), (&json!(false), &json!(["other.example.com"])), "{s}");

    // The endpoint's own switch decides about HSTS, whatever the profile says.
    site_action("apply", &site(json!({ "hsts": false }))).await.unwrap();
    get("shop.example.com", "https://shop.example.com/", |got| {
        got.is_some_and(|g| g.contains("from-the-app") && !g.contains("Strict-Transport-Security"))
    });
    site_action("apply", &site(json!({}))).await.unwrap();

    // A name Let's Encrypt refuses does not take the others down.
    let two = json!({ "domains": ["shop.example.com", "www.example.com"] });
    std::fs::write("/tmp/refuse", "www.example.com").unwrap();
    let r = site_action("apply", &site(two.clone())).await.unwrap();
    assert_eq!(r["certificate"]["uncovered"], json!(["www.example.com"]), "{r}");
    assert!(r["warnings"][0].as_str().unwrap().contains("www.example.com (no valid A records found)"), "{r}");
    get("shop.example.com", "https://shop.example.com/", has("from-the-app"));
    assert!(site_action("renew", &site(two.clone())).await.is_err(), "a refused renewal is a failure");
    std::fs::remove_file("/tmp/refuse").unwrap();
    let r = site_action("renew", &site(two.clone())).await.unwrap();
    assert_eq!(r["certificate"]["uncovered"], json!([]), "{r}");
    get("www.example.com", "https://www.example.com/", has("from-the-app"));

    // Secrets in the log are named, never shown; masked, they do not get there.
    get("shop.example.com", "https://shop.example.com/?access_token=abc123", has("from-the-app"));
    let r = site_action("apply", &site(two.clone())).await.unwrap();
    let said = r["warnings"].to_string();
    assert!(said.contains("access_token") && !said.contains("abc123"), "{said}");
    let mut masked = two;
    masked["access_log_query"] = json!("masked");
    site_action("apply", &site(masked.clone())).await.unwrap();
    std::thread::sleep(Duration::from_secs(1));
    get("shop.example.com", "https://shop.example.com/?access_token=def456", has("from-the-app"));
    std::thread::sleep(Duration::from_millis(200));
    let log = read("/var/log/nginx/forge/shop.access.log");
    assert!(log.contains("access_token=***") && !log.contains("def456"), "{log}");

    // With no other site to answer them, Forge's would get unknown names and
    // the bare address: they are refused. Forge's check of the edge is not.
    assert!(sh("rm /etc/nginx/sites-enabled/default /etc/nginx/sites-enabled/others").0);
    site_action("apply", &site(masked.clone())).await.unwrap();

    for name in ["nobody.example.com", "127.0.0.1"] {
        get(name, &format!("http://{name}/"), |g| g.is_none());
        get(name, &format!("https://{name}/"), |g| g.is_none());
    }

    get("shop.example.com", "https://shop.example.com/", has("from-the-app"));
    get("forge-health", "http://127.0.0.1/", has("204 No Content"));

    // The site can answer unknown names itself, and stop doing so.
    let mut default = masked.clone();
    default["default_site"] = json!(true);
    site_action("apply", &site(default)).await.unwrap();
    get("nobody.example.com", "https://nobody.example.com/", has("from-the-app"));
    site_action("apply", &site(masked.clone())).await.unwrap();
    get("nobody.example.com", "https://nobody.example.com/", |g| g.is_none());

    // Not where somebody else does already: the refusal names the file.
    let own = "/etc/nginx/conf.d/own-default.conf";
    std::fs::write(own, "server {\n    listen 80 default_server;\n    server_name _;\n    return 404;\n}\n").unwrap();
    std::fs::remove_file("/etc/nginx/forge/sites/_unknown.conf").unwrap();
    let mut second = masked.clone();
    second["default_site"] = json!(true);
    let e = site_action("apply", &site(second)).await.unwrap_err().to_string();
    assert!(e.contains("already answers unknown names") && e.contains(own), "{e}");
    assert!(!read("/etc/nginx/forge/sites/shop.conf").contains("default_server"));
    std::fs::remove_file(own).unwrap();

    // The helper sums what passed; a line for each request is in the log.
    let traffic = forge_agent::fabric::traffic::read().unwrap().unwrap();
    assert!(traffic["shop.example.com"].requests > 0, "{traffic:?}");

    // Nothing is left behind.
    run_op(&profile(json!({ "op": "remove" }))).await.unwrap();
    assert_eq!(read("/etc/nginx/nginx.conf"), main);
    assert!(!read("/etc/nginx/forge/sites/shop.conf").contains("ingress profile"));
    site_action("remove", &site(masked)).await.unwrap();
    assert!(!std::path::Path::new("/etc/nginx/forge/sites/_unknown.conf").exists());
    assert!(sh("ln -s ../sites-available/others /etc/nginx/sites-enabled/others && nginx -t && nginx -s reload").0);
    assert_eq!(other(), before);
}
