//! Tests of taking over `nginx.conf` directives.

use super::*;

const DEBIAN: &str = "user www-data;\nevents {\n\tworker_connections 768;\n}\nhttp {\n\tsendfile on;\n\tkeepalive_timeout 65;\n\tgzip on;\n\t# gzip_proxied any;\n\tserver {\n\t\tgzip off;\n\t}\n\tinclude /etc/nginx/conf.d/*.conf;\n}\n";

#[test]
fn comments_only_top_level_http_duplicates_and_restores() {
    let n = NginxSettings::default();
    let names = n.directives();
    assert!(names.contains(&"gzip") && names.contains(&"keepalive_timeout"));
    let t = take_over(DEBIAN, &names);
    assert!(t.contains("\t# forge-managed: gzip on;\n"));
    assert!(t.contains("\t# forge-managed: keepalive_timeout 65;\n"));
    assert!(t.contains("\t\tgzip off;\n"), "nested blocks untouched");
    assert!(t.contains("\tsendfile on;\n") && t.contains("\t# gzip_proxied any;\n"));
    assert_eq!(take_over(&t, &names), t, "idempotent");
    assert_eq!(give_back(&t), DEBIAN);
}
