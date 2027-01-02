//! Tests of taking over `nginx.conf` directives.

use super::*;

const DEBIAN: &str = "user www-data;\nevents {\n\tworker_connections 768;\n}\nhttp {\n\tsendfile on;\n\tkeepalive_timeout 65;\n\tgzip on;\n\t# gzip_proxied any;\n\tserver {\n\t\tgzip off;\n\t}\n\tinclude /etc/nginx/conf.d/*.conf;\n}\n";

#[test]
fn comments_only_top_level_http_duplicates_and_restores() {
    assert!(NginxSettings::default().directives().is_empty(), "the file of the distribution stays");
    let custom = "gzip on;\nkeepalive_timeout 5s;\nadd_header X-A b;\nmap $uri $x { default 1; }".into();
    let names = NginxSettings { custom, ..NginxSettings::default() }.directives();
    assert_eq!(names, ["gzip", "keepalive_timeout"]);
    let t = take_over(DEBIAN, &names);
    assert!(t.contains("\t# forge-managed: gzip on;\n"));
    assert!(t.contains("\t# forge-managed: keepalive_timeout 65;\n"));
    assert!(t.contains("\t\tgzip off;\n"), "nested blocks untouched");
    assert!(t.contains("\tsendfile on;\n") && t.contains("\t# gzip_proxied any;\n"));
    assert_eq!(take_over(&t, &names), t, "idempotent");
    assert_eq!(give_back(&t), DEBIAN);
}

/// The rules another team wrote for the whole node keep working.
#[test]
fn what_decides_who_may_reach_a_site_is_never_taken_over() {
    let custom = "deny 192.0.2.7;\nallow all;\nsatisfy any;\nauth_basic off;\nlimit_req zone=a burst=5;\n\
        limit_req_dry_run on;\nreal_ip_header X-Real-IP;\nproxy_set_header X-A b;\nproxy_hide_header X-B;\n\
        error_page 404 /x;\nsub_filter a b;\ntcp_nopush off;"
        .into();
    let names = NginxSettings { custom, ..NginxSettings::default() }.directives();
    assert_eq!(names, ["tcp_nopush"]);

    let conf = "http {\n\tdeny 192.0.2.0/24;\n\ttcp_nopush on;\n}\n";
    assert_eq!(
        take_over(conf, &names),
        "http {\n\tdeny 192.0.2.0/24;\n\t# forge-managed: tcp_nopush on;\n}\n",
        "only what Nginx takes once"
    );
}

/// A name added to the allow list has to be put on one side here.
#[test]
fn every_allowed_directive_is_replaceable_or_stays() {
    const STAYS: &str = "location if limit_except upstream server map geo split_clients return rewrite break set \
        internal error_page listen server_name add_header add_trailer ignore_invalid_headers underscores_in_headers \
        recursive_error_pages keepalive least_conn ip_hash hash random zone proxy_pass proxy_set_header \
        proxy_hide_header proxy_pass_header proxy_redirect proxy_cookie_path proxy_cookie_domain proxy_cookie_flags \
        proxy_intercept_errors proxy_ignore_headers proxy_method proxy_set_body proxy_pass_request_body \
        proxy_pass_request_headers proxy_ssl_server_name proxy_ssl_name proxy_ssl_protocols proxy_ssl_ciphers \
        proxy_bind grpc_pass grpc_set_header grpc_hide_header limit_req limit_req_status limit_req_log_level \
        limit_req_dry_run limit_req_zone limit_conn limit_conn_status limit_conn_log_level limit_conn_dry_run \
        limit_conn_zone allow deny satisfy auth_request auth_request_set valid_referers real_ip_header \
        set_real_ip_from real_ip_recursive gzip_disable sub_filter sub_filter_once sub_filter_types \
        sub_filter_last_modified mirror mirror_request_body ssl_early_data auth_basic proxy_cache proxy_cache_key \
        proxy_cache_valid proxy_cache_bypass proxy_no_cache proxy_cache_methods proxy_cache_min_uses \
        proxy_cache_use_stale proxy_cache_lock proxy_cache_lock_timeout proxy_cache_revalidate \
        proxy_cache_background_update";
    let stays: Vec<&str> = STAYS.split_whitespace().collect();

    for name in crate::sites::allowed_directives() {
        assert!(REPLACEABLE.contains(&name) != stays.contains(&name), "decide about `{name}`");
    }
}
