//! Taking over and giving back `nginx.conf` directives Forge sets globally.

/// Marker for `nginx.conf` lines Forge took over.
pub const TAKEN_OVER: &str = "# forge-managed: ";

/// `http {}` directives Nginx takes once and that decide nothing about who may
/// reach a site: the only ones Forge takes over. Leaving out any other one
/// (`deny`, `add_header`, `real_ip_header`, ..) would change the sites of
/// others; Nginx adds those up, or `nginx -t` names the duplicate.
pub(crate) const REPLACEABLE: &[&str] = &[
    "absolute_redirect",
    "charset",
    "chunked_transfer_encoding",
    "client_body_buffer_size",
    "client_body_timeout",
    "client_header_buffer_size",
    "client_header_timeout",
    "client_max_body_size",
    "default_type",
    "etag",
    "expires",
    "grpc_buffer_size",
    "grpc_connect_timeout",
    "grpc_read_timeout",
    "grpc_send_timeout",
    "gzip",
    "gzip_buffers",
    "gzip_comp_level",
    "gzip_http_version",
    "gzip_min_length",
    "gzip_proxied",
    "gzip_types",
    "gzip_vary",
    "http2",
    "http2_max_concurrent_streams",
    "if_modified_since",
    "keepalive_requests",
    "keepalive_time",
    "keepalive_timeout",
    "large_client_header_buffers",
    "limit_rate",
    "limit_rate_after",
    "log_not_found",
    "log_subrequest",
    "map_hash_bucket_size",
    "map_hash_max_size",
    "merge_slashes",
    "msie_padding",
    "msie_refresh",
    "output_buffers",
    "port_in_redirect",
    "postpone_output",
    "proxy_buffer_size",
    "proxy_buffering",
    "proxy_buffers",
    "proxy_busy_buffers_size",
    "proxy_connect_timeout",
    "proxy_headers_hash_bucket_size",
    "proxy_headers_hash_max_size",
    "proxy_http_version",
    "proxy_max_temp_file_size",
    "proxy_next_upstream",
    "proxy_next_upstream_timeout",
    "proxy_next_upstream_tries",
    "proxy_read_timeout",
    "proxy_request_buffering",
    "proxy_send_timeout",
    "proxy_socket_keepalive",
    "reset_timedout_connection",
    "resolver",
    "resolver_timeout",
    "rewrite_log",
    "send_timeout",
    "sendfile",
    "server_name_in_redirect",
    "server_names_hash_bucket_size",
    "server_names_hash_max_size",
    "server_tokens",
    "ssl_buffer_size",
    "ssl_ciphers",
    "ssl_prefer_server_ciphers",
    "ssl_protocols",
    "ssl_session_cache",
    "ssl_session_tickets",
    "ssl_session_timeout",
    "tcp_nodelay",
    "tcp_nopush",
    "uninitialized_variable_warn",
    "variables_hash_bucket_size",
    "variables_hash_max_size",
];

/// Comments out `names` directly inside the `http {}` block of `nginx.conf`
/// (they are set in Forge's global config instead). Returns the new text.
#[must_use]
pub fn take_over(conf: &str, names: &[String]) -> String {
    let mut depth = 0i32;
    let mut in_http = false;
    let mut out = String::with_capacity(conf.len() + 128);

    for line in conf.split_inclusive('\n') {
        let t = line.trim_start();
        let first = t.split(|c: char| c.is_whitespace() || c == ';').next().unwrap_or("");
        let code = t.split('#').next().unwrap_or("");

        if depth == 0 && first == "http" {
            in_http = true;
        }

        if in_http && depth == 1 && !t.starts_with('#') && names.iter().any(|n| n == first) {
            let indent = &line[..line.len() - t.len()];
            out.push_str(indent);
            out.push_str(TAKEN_OVER);
            out.push_str(t);
        } else {
            out.push_str(line);
        }

        depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;

        if in_http && depth == 0 && code.contains('}') {
            in_http = false;
        }
    }

    out
}

/// Undoes [`take_over`] and [`super::with_worker_connections`].
#[must_use]
pub fn give_back(conf: &str) -> String {
    conf.split_inclusive('\n')
        .filter(|l| !l.trim_end().ends_with(super::worker_limits::ADDED))
        .map(|l| l.replacen(TAKEN_OVER, "", 1))
        .collect()
}
