use super::*;

/// The blocks for a node whose files can all be read.
fn catch_all(dump: &str, rejects: bool) -> Option<String> {
    super::catch_all(dump, rejects).unwrap()
}

fn dump(files: &[(&str, &str)]) -> String {
    let body: String = files.iter().map(|(p, t)| format!("# configuration file {p}:\n{t}\n")).collect();
    format!("{body}nginx: the configuration file /etc/nginx/nginx.conf syntax is ok\n")
}

const SHOP: (&str, &str) = (
    "/etc/nginx/forge/sites/shop.conf",
    "server {\n    listen 80;\n    listen [::]:80;\n    server_name shop.example.com;\n}\n\
     server {\n    listen 443 ssl http2;\n    listen [::]:443 ssl http2;\n    server_name shop.example.com;\n    ssl_certificate /etc/x/fullchain.pem;\n    ssl_certificate_key /etc/x/privkey.pem;\n}\n",
);

#[test]
fn unknown_names_are_refused_when_an_endpoint_would_answer_them() {
    let c = catch_all(&dump(&[("/etc/nginx/nginx.conf", "events {\n}\nhttp {\n}"), SHOP]), true).unwrap();

    assert!(
        c.contains("    listen 80 default_server;\n    listen [::]:80 default_server;\n    server_name _;\n"),
        "{c}"
    );
    assert!(c.contains("return 444;"));
    assert!(c.contains("    listen 443 ssl http2 default_server;\n"));
    assert!(c.contains("ssl_reject_handshake on;") && !c.contains("ssl_certificate "));

    // The check of the edges asks for this name on the bare address.
    assert!(c.contains("    server_name forge-health;\n    access_log off;\n    return 204;\n"), "{c}");
    statements(&c).unwrap();
}

#[test]
fn an_older_nginx_hangs_up_after_the_handshake() {
    let c = catch_all(&dump(&[SHOP]), false).unwrap();
    assert!(
        c.contains(
            "    ssl_certificate /etc/x/fullchain.pem;\n    ssl_certificate_key /etc/x/privkey.pem;\n    return 444;"
        ),
        "{c}"
    );
    assert!(!c.contains("ssl_reject_handshake"));

    assert!(rejects_handshakes("nginx version: nginx/1.24.0 (Ubuntu)"));
    assert!(rejects_handshakes("nginx version: nginx/1.19.4"));
    assert!(!rejects_handshakes("nginx version: nginx/1.18.0 (Ubuntu)"));
    assert!(!rejects_handshakes("what"));
}

/// Another team decided who answers: nothing changes for them.
#[test]
fn a_default_of_others_stays() {
    let marked = (
        "/etc/nginx/sites-enabled/own",
        "server {\n listen 80 default_server;\n listen [::]:80 default_server;\n listen 443 ssl default_server;\n listen [::]:443 ssl default_server;\n}",
    );
    assert_eq!(catch_all(&dump(&[SHOP, marked]), true), None);

    let first = (
        "/etc/nginx/conf.d/own.conf",
        "server {\n listen *:80;\n listen 0.0.0.0:443 ssl;\n server_name a.example.net;\n}",
    );
    let c = catch_all(&dump(&[first, SHOP]), true).unwrap();
    assert!(!c.contains("listen 80 ") && c.contains("listen [::]:80 default_server;"), "IPv6 is Forge's alone: {c}");

    let last = catch_all(&dump(&[SHOP, first]), true).unwrap();
    assert!(last.contains("listen 80 default_server;"), "Forge's endpoint answered before: {last}");
}

#[test]
fn its_own_file_an_unreadable_one_and_one_address_do_not_count() {
    let with = catch_all(&dump(&[SHOP]), true).unwrap();
    assert_eq!(catch_all(&dump(&[(CATCH_ALL_CONF, &with), SHOP]), true), Some(with));

    let broken = ("/etc/nginx/conf.d/lua.conf", "server { listen 80; content_by_lua_block { x = \"}\" ");
    assert_eq!(
        super::catch_all(&dump(&[SHOP, broken]), true),
        Err(UnreadableConfig("/etc/nginx/conf.d/lua.conf".into())),
        "nobody can tell: not the same as nothing to do"
    );

    let one = ("/etc/nginx/conf.d/one.conf", "server {\n listen 192.0.2.1:443 ssl;\n listen unix:/run/x.sock;\n}");
    assert!(catch_all(&dump(&[one, SHOP]), true).unwrap().contains("listen 443 ssl"));
    assert_eq!(catch_all(&dump(&[]), true), None, "no endpoint, no blocks");
}

/// RHEL keeps a server block in `nginx.conf`, behind the include.
#[test]
fn files_are_read_where_they_are_included() {
    let main = |text: &str| {
        dump(&[
            ("/etc/nginx/nginx.conf", text),
            ("/etc/nginx/conf.d/forge.conf", "include /etc/nginx/forge/sites/*.conf;"),
            SHOP,
        ])
    };
    let own = "server {\n listen 80;\n listen [::]:80;\n server_name _;\n }";
    let behind = main(&format!("http {{\n include conf.d/*.conf;\n {own}\n}}"));
    assert!(catch_all(&behind, true).unwrap().contains("listen 80 default_server;"));

    let before = main(&format!("http {{\n {own}\n include conf.d/*.conf;\n}}"));
    assert!(!catch_all(&before, true).unwrap().contains("listen 80 default_server;"));

    assert!(included("conf.d/*.conf", "/etc/nginx/conf.d/a.conf"));
    assert!(included("/etc/nginx/mime.types", "/etc/nginx/mime.types"));
    assert!(included("/etc/*/sites-*/*", "/etc/nginx/sites-enabled/shop"));
    assert!(!included("conf.d/*.conf", "/etc/nginx/conf.d/sub/a.conf"));
    assert!(!included("conf.d/*.conf", "/etc/nginx/conf.d/a.conf.bak"));
}

#[test]
fn the_sites_of_others_are_named() {
    let own = (
        "/etc/nginx/sites-enabled/own",
        "server {\n listen 80;\n server_name b.example.net a.example.net;\n}\nserver {\n server_name _;\n}",
    );
    assert_eq!(other_sites(&dump(&[SHOP, own])), ["a.example.net", "b.example.net"]);
    assert!(other_sites(&dump(&[SHOP])).is_empty());
}

#[test]
fn who_else_answers_unknown_names_is_named() {
    let own = "/etc/nginx/forge/sites/shop.conf";
    let mine = (own, "server {\n    listen 80 default_server;\n}\n");
    let other = ("/etc/nginx/sites-enabled/own", "server {\n listen 0.0.0.0:80 default_server;\n}\n");
    let refusing = (CATCH_ALL_CONF, "server {\n    listen 80 default_server;\n}\n");
    let taken = |files: &[(&str, &str)], ports: &[u16]| default_elsewhere(&dump(files), own, ports).unwrap();

    assert_eq!(taken(&[mine, other], &[80, 443]).as_deref(), Some("/etc/nginx/sites-enabled/own"));
    assert_eq!(taken(&[other, mine], &[80]).as_deref(), Some("/etc/nginx/sites-enabled/own"));
    assert_eq!(taken(&[mine, other], &[443]), None, "another port");
    assert_eq!(taken(&[mine, refusing], &[80]), None, "Forge's own blocks make room");
    assert_eq!(taken(&[SHOP], &[80, 443]), None, "nobody is marked");
}
