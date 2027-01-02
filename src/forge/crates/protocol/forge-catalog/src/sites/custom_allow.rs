//! What custom Nginx configuration may contain: the error type and the allow lists.

use serde::Serialize;

/// A refused custom configuration: where and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomError {
    /// 1-based line of the offending statement.
    pub line: usize,
    /// The refused directive, when one was read.
    pub directive: Option<String>,
    pub message: String,
}

impl std::fmt::Display for CustomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for CustomError {}

impl CustomError {
    pub(crate) fn at(line: usize, message: impl Into<String>) -> Self {
        Self { line, directive: None, message: message.into() }
    }
}

/// Directives a custom block may use (site blocks sit inside `server {}`,
/// the profile's global block at `http {}` level). An allowlist: nothing that
/// takes a file path (nginx opens files as root), changes the nginx process,
/// or loads code. `nginx -t` on the edge still checks where each one may go.
pub(crate) const ALLOWED: &[&str] = &[
    // Blocks and flow.
    "location",
    "if",
    "limit_except",
    "upstream",
    "server",
    "map",
    "geo",
    "split_clients",
    "return",
    "rewrite",
    "break",
    "set",
    "internal",
    "error_page",
    "default_type",
    "charset",
    "listen",
    "server_name",
    "absolute_redirect",
    "port_in_redirect",
    "server_name_in_redirect",
    "merge_slashes",
    "if_modified_since",
    "etag",
    "expires",
    "add_header",
    "add_trailer",
    "server_tokens",
    "ignore_invalid_headers",
    "underscores_in_headers",
    "chunked_transfer_encoding",
    "recursive_error_pages",
    "msie_padding",
    "msie_refresh",
    "log_not_found",
    "log_subrequest",
    "rewrite_log",
    "uninitialized_variable_warn",
    // Upstream blocks.
    "keepalive",
    "keepalive_requests",
    "keepalive_time",
    "keepalive_timeout",
    "least_conn",
    "ip_hash",
    "hash",
    "random",
    "zone",
    // Proxying.
    "proxy_pass",
    "proxy_set_header",
    "proxy_hide_header",
    "proxy_pass_header",
    "proxy_http_version",
    "proxy_buffering",
    "proxy_buffers",
    "proxy_buffer_size",
    "proxy_busy_buffers_size",
    "proxy_read_timeout",
    "proxy_send_timeout",
    "proxy_connect_timeout",
    "proxy_redirect",
    "proxy_cookie_path",
    "proxy_cookie_domain",
    "proxy_cookie_flags",
    "proxy_intercept_errors",
    "proxy_next_upstream",
    "proxy_next_upstream_tries",
    "proxy_next_upstream_timeout",
    "proxy_request_buffering",
    "proxy_max_temp_file_size",
    "proxy_ignore_headers",
    "proxy_method",
    "proxy_set_body",
    "proxy_pass_request_body",
    "proxy_pass_request_headers",
    "proxy_ssl_server_name",
    "proxy_ssl_name",
    "proxy_ssl_protocols",
    "proxy_ssl_ciphers",
    "proxy_socket_keepalive",
    "proxy_bind",
    "proxy_headers_hash_max_size",
    "proxy_headers_hash_bucket_size",
    "grpc_pass",
    "grpc_set_header",
    "grpc_hide_header",
    "grpc_read_timeout",
    "grpc_send_timeout",
    "grpc_connect_timeout",
    "grpc_buffer_size",
    // Clients, limits and access.
    "client_max_body_size",
    "client_body_buffer_size",
    "client_body_timeout",
    "client_header_timeout",
    "client_header_buffer_size",
    "large_client_header_buffers",
    "send_timeout",
    "reset_timedout_connection",
    "limit_req",
    "limit_req_status",
    "limit_req_log_level",
    "limit_req_dry_run",
    "limit_req_zone",
    "limit_conn",
    "limit_conn_status",
    "limit_conn_log_level",
    "limit_conn_dry_run",
    "limit_conn_zone",
    "limit_rate",
    "limit_rate_after",
    "allow",
    "deny",
    "satisfy",
    "auth_request",
    "auth_request_set",
    "valid_referers",
    "real_ip_header",
    "set_real_ip_from",
    "real_ip_recursive",
    // Content.
    "gzip",
    "gzip_types",
    "gzip_proxied",
    "gzip_min_length",
    "gzip_comp_level",
    "gzip_vary",
    "gzip_disable",
    "gzip_http_version",
    "gzip_buffers",
    "sub_filter",
    "sub_filter_once",
    "sub_filter_types",
    "sub_filter_last_modified",
    "mirror",
    "mirror_request_body",
    "sendfile",
    "tcp_nopush",
    "tcp_nodelay",
    "postpone_output",
    "output_buffers",
    "resolver",
    "resolver_timeout",
    "http2",
    "http2_max_concurrent_streams",
    "ssl_protocols",
    "ssl_ciphers",
    "ssl_prefer_server_ciphers",
    "ssl_session_cache",
    "ssl_session_timeout",
    "ssl_session_tickets",
    "ssl_buffer_size",
    "ssl_early_data",
    "variables_hash_max_size",
    "variables_hash_bucket_size",
    "map_hash_max_size",
    "map_hash_bucket_size",
    "server_names_hash_max_size",
    "server_names_hash_bucket_size",
];
/// Blocks whose entries are data (`key value;`), not directives. Their only
/// directive that reads a file, `include`, is refused.
pub(crate) const DATA_BLOCKS: &[&str] = &["map", "geo", "split_clients"];

/// Cache and auth directives that take no file path, also allowed in custom
/// configuration (the cache zone and the user file are Forge's).
pub(crate) const ALLOWED_EXTRA: &[&str] = &[
    "auth_basic",
    "proxy_cache",
    "proxy_cache_key",
    "proxy_cache_valid",
    "proxy_cache_bypass",
    "proxy_no_cache",
    "proxy_cache_methods",
    "proxy_cache_min_uses",
    "proxy_cache_use_stale",
    "proxy_cache_lock",
    "proxy_cache_lock_timeout",
    "proxy_cache_revalidate",
    "proxy_cache_background_update",
];

/// Every directive a custom block may use.
#[cfg(test)]
pub(crate) fn allowed_directives() -> impl Iterator<Item = &'static str> {
    ALLOWED.iter().chain(ALLOWED_EXTRA).copied()
}

/// One statement of a free nginx block: its words (the directive name
/// first), the block it sits in and its line.
#[derive(Debug)]
pub(crate) struct Stmt {
    pub(crate) words: Vec<String>,
    pub(crate) parent: Option<String>,
    pub(crate) line: usize,
}
