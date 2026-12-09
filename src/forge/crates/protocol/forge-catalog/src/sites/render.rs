//! Rendering a site as Caddyfile.

use super::*;

impl SiteSpec {
    /// One `location`, by the route's kind.
    pub(crate) fn location(&self, r: &Route<'_>) -> String {
        let up = self.upstream_name();

        match r.kind {
            RuleKind::Redirect => match r.redirect {
                Some(to) => format!("    {} {{\n        {}\n    }}\n", r.open, features::redirect_return(to)),
                None => String::new(),
            },
            RuleKind::Static => match r.static_root {
                Some(s) => format!(
                    "    {} {{\n        root {};\n        index {};\n        disable_symlinks if_not_owner from=$document_root;\n\
                     \x20       if ($uri ~ \"/\\.\") {{\n            return 404;\n        }}\n        try_files $uri $uri/ {};\n    }}\n",
                    r.open,
                    s.root,
                    s.index,
                    if s.spa { format!("/{}", s.index) } else { "=404".into() },
                ),
                None => String::new(),
            },
            RuleKind::Proxy | RuleKind::Balancer => {
                let ws = if r.websockets {
                    format!(
                        "        proxy_set_header Upgrade $http_upgrade;\n        proxy_set_header Connection ${up}_upgrade;\n"
                    )
                } else {
                    String::new()
                };

                let limit = if self.rate_limit > 0 {
                    let burst = if self.rate_burst > 0 { self.rate_burst } else { self.rate_limit * 2 };
                    format!("        limit_req zone={up}_rl burst={burst} nodelay;\n")
                } else {
                    String::new()
                };

                let o = r.proxy;
                let host = if o.preserve_host { "$host" } else { "$proxy_host" };
                let strip = if o.strip_prefix { "/" } else { "" };
                let mut extra = String::new();

                if !o.buffering {
                    extra.push_str("        proxy_buffering off;\n");
                }

                if let Some(c) = &self.cache {
                    extra.push_str(&format!(
                        "        proxy_cache {up}_cache;\n        proxy_cache_key \"{}\";\n        proxy_cache_valid 200 301 302 {}m;\n",
                        c.key, c.ttl_minutes
                    ));

                    if c.ignore_headers {
                        extra.push_str("        proxy_ignore_headers Cache-Control Expires Set-Cookie;\n");
                    }

                    if !c.extensions.is_empty() {
                        extra.push_str(&format!(
                            "        proxy_no_cache ${up}_nocache;\n        proxy_cache_bypass ${up}_nocache;\n"
                        ));
                    }
                }

                format!(
                    "    {open} {{\n{limit}        proxy_pass http://{upstream}{strip};\n        proxy_http_version 1.1;\n{ws}\
                     \x20       proxy_set_header Host {host};\n        proxy_set_header X-Real-IP $remote_addr;\n\
                     \x20       proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n        proxy_set_header X-Forwarded-Proto $scheme;\n\
                     \x20       proxy_set_header X-Forwarded-Host $host;\n\
                     \x20       proxy_read_timeout {read}s;\n        proxy_connect_timeout {connect}s;\n\
                     \x20       proxy_next_upstream error timeout http_502 http_503 http_504;\n{extra}    }}\n",
                    open = r.open,
                    upstream = r.upstream,
                    read = o.read_timeout_s,
                    connect = o.connect_timeout_s,
                )
            }
        }
    }

    /// Every `location` serving requests: path redirects, path rules, then
    /// the default `/` rule.
    pub(crate) fn locations(&self) -> String {
        let up = self.upstream_name();
        let mut o = String::new();

        for r in self.redirects.iter().filter(|r| r.is_path()) {
            o.push_str(&format!("    location = {} {{\n        {}\n    }}\n", r.from, r.ret()));
        }

        for (i, r) in self.rules.iter().enumerate() {
            o.push_str(&self.location(&Route {
                open: r.location(),
                kind: r.kind,
                upstream: self.rule_upstream(i),
                proxy: &r.proxy,
                websockets: r.websockets,
                redirect: r.redirect.as_ref(),
                static_root: r.static_root.as_ref(),
            }));
        }

        o.push_str(&self.location(&Route {
            open: "location /".into(),
            kind: self.kind,
            upstream: up,
            proxy: &self.proxy,
            websockets: self.websockets,
            redirect: self.redirect.as_ref(),
            static_root: self.static_root.as_ref(),
        }));

        o
    }

    /// `http {}`-level definitions: rate zone, cache, maps and upstreams.
    pub(crate) fn http_level(&self) -> String {
        let up = self.upstream_name();
        let mut o = String::new();

        if self.rate_limit > 0 {
            o.push_str(&format!("limit_req_zone $binary_remote_addr zone={up}_rl:10m rate={}r/s;\n", self.rate_limit));
        }

        if let Some(c) = &self.cache {
            o.push_str(&format!(
                "proxy_cache_path {} levels=1:2 keys_zone={up}_cache:10m max_size={}m inactive={}m use_temp_path=off;\n",
                self.cache_path(),
                c.max_size_mb,
                c.ttl_minutes.max(10),
            ));

            if !c.extensions.is_empty() {
                o.push_str(&format!(
                    "map $uri ${up}_nocache {{\n    default 1;\n    \"~*\\.{}$\" 0;\n}}\n",
                    features::ext_group(&c.extensions)
                ));
            }
        }

        if let Some(h) = &self.access.hotlink {
            o.push_str(&format!(
                "map $uri ${up}_hotlink {{\n    default 0;\n    \"~*\\.{}$\" 1;\n}}\n",
                features::ext_group(&h.extensions)
            ));
        }

        if self.kind.proxies() {
            o.push_str(&upstream_block(&up, &self.upstreams, &self.standby, &self.weights, self.balance));
        } else {
            o.push('\n');
        }

        // Rules with the same targets share the first one's block.
        for (i, r) in self.rules.iter().enumerate().filter(|(i, r)| r.kind.proxies() && self.rule_owns_upstream(*i)) {
            o.push_str(&upstream_block(
                &format!("{up}_r{}", i + 1),
                &r.upstreams,
                &r.standby,
                &std::collections::BTreeMap::new(),
                r.balance,
            ));
        }

        o
    }

    /// The upstream block rule `i` proxies to: the first proxying rule with
    /// the same targets, standby and balance, so identical rules share one.
    pub(crate) fn rule_upstream(&self, i: usize) -> String {
        let up = self.upstream_name();
        let Some(r) = self.rules.get(i) else { return format!("{up}_r{}", i + 1) };
        let first = self
            .rules
            .iter()
            .position(|o| {
                o.kind.proxies() && o.upstreams == r.upstreams && o.standby == r.standby && o.balance == r.balance
            })
            .filter(|&j| j < i)
            .unwrap_or(i);

        format!("{up}_r{}", first + 1)
    }

    /// Whether rule `i` writes its own upstream block (no earlier rule
    /// shares its targets).
    pub(crate) fn rule_owns_upstream(&self, i: usize) -> bool {
        self.rule_upstream(i) == format!("{}_r{}", self.upstream_name(), i + 1)
    }

    /// Server-level access control, compression and domain redirects (in
    /// every `server` block that serves the endpoint).
    pub(crate) fn server_level(&self) -> String {
        let up = self.upstream_name();
        let mut o = String::new();
        let a = &self.access;

        for d in &a.deny {
            o.push_str(&format!("    deny {d};\n"));
        }

        for d in &a.allow {
            o.push_str(&format!("    allow {d};\n"));
        }

        if !a.allow.is_empty() {
            o.push_str("    deny all;\n");
        }

        if let Some(b) = &a.basic_auth {
            o.push_str(&format!(
                "    auth_basic \"{}\";\n    auth_basic_user_file {};\n",
                b.realm,
                self.htpasswd_path()
            ));
        }

        if let Some(h) = &a.hotlink {
            let refs: String = h.referers.iter().map(|r| format!(" {r}")).collect();
            o.push_str(&format!(
                "    valid_referers none blocked server_names{refs};\n    set ${up}_hl \"${{{up}_hotlink}}${{invalid_referer}}\";\n\
                 \x20   if (${up}_hl = 11) {{\n        return 403;\n    }}\n"
            ));
        }

        if let Some(g) = &self.gzip {
            o.push_str(&format!(
                "    gzip on;\n    gzip_comp_level {};\n    gzip_types {};\n    gzip_proxied any;\n    gzip_vary on;\n",
                g.level,
                if g.types.is_empty() { "text/plain".into() } else { g.types.join(" ") },
            ));
        }

        for r in self.redirects.iter().filter(|r| !r.is_path()) {
            o.push_str(&format!("    if ($host = {}) {{\n        {}\n    }}\n", r.from, r.ret()));
        }

        o
    }

    /// The ACME challenge locations (always served, whatever access rules say).
    pub(crate) fn acme_locations(&self) -> String {
        let up = self.upstream_name();
        let open = if self.access.restricts() { "        allow all;\n        auth_basic off;\n" } else { "" };

        if self.tls == Tls::Acme && !self.acme_peers.is_empty() {
            // Not here: ask the peers once (the hop header stops loops); a
            // peer answering 404 passes to the next one.
            format!(
                "    location ^~ /.well-known/acme-challenge/ {{\n{open}        root {ACME_ROOT};\n        try_files $uri @{up}_acme;\n    }}\n\
                 \x20   location @{up}_acme {{\n{open}        if ($http_x_forge_acme_hop) {{\n            return 404;\n        }}\n\
                 \x20       proxy_pass http://{up}_acme;\n        proxy_set_header Host $host;\n        proxy_set_header X-Forge-Acme-Hop 1;\n\
                 \x20       proxy_next_upstream error timeout http_404;\n        proxy_connect_timeout 3s;\n    }}\n"
            )
        } else {
            format!("    location ^~ /.well-known/acme-challenge/ {{\n{open}        root {ACME_ROOT};\n    }}\n")
        }
    }

    /// Renders the managed config (the read-only main configuration).
    /// `with_tls` adds the HTTPS server (the certificate must exist); without
    /// it only HTTP (+ ACME challenge) is served.
    #[must_use]
    pub fn render(&self, with_tls: bool) -> String {
        let names = self.domains.join(" ");
        let up = self.upstream_name();
        let common = format!(
            "{}    client_max_body_size {}m;\n    include {};\n",
            self.server_level(),
            self.max_body_mb,
            self.custom_path()
        );
        let acme = self.acme_locations();

        let http_body = if with_tls && self.force_https {
            let port = if self.https_port == 443 { String::new() } else { format!(":{}", self.https_port) };
            format!("    location / {{\n        return 301 https://$host{port}$request_uri;\n    }}\n")
        } else {
            format!("{common}{}", self.locations())
        };

        let mut out = format!(
            "# Managed by Orbyn Forge — endpoint `{name}`. Forge rewrites this file on every apply; put your own directives in {custom}.\n\
             map $http_upgrade ${up}_upgrade {{\n    default upgrade;\n    ''      close;\n}}\n",
            name = self.name,
            custom = self.custom_path(),
        );
        out.push_str(&self.log_formats());
        let logs = self.log_lines();
        out.push_str(&self.http_level());

        if self.tls == Tls::Acme && !self.acme_peers.is_empty() {
            let peers: String = self
                .acme_peers
                .iter()
                .map(|p| if p.contains(':') { format!("    server {p};\n") } else { format!("    server {p}:80;\n") })
                .collect();
            out.push_str(&format!("upstream {up}_acme {{\n{peers}}}\n\n"));
        }

        let hp = self.http_port;
        out.push_str(&format!(
            "server {{\n    listen {hp};\n    listen [::]:{hp};\n    server_name {names};\n{logs}{acme}{http_body}}}\n"
        ));

        if with_tls {
            let (crt, key) = self.cert_files();
            let sp = self.https_port;
            let hsts =
                if self.hsts { "    add_header Strict-Transport-Security \"max-age=31536000\" always;\n" } else { "" };

            // HTTP/2 uses the `listen ... ssl http2` form, not `http2 on;`:
            // the App Store installs the distro package (1.18 on Debian 11 /
            // Ubuntu 22.04, 1.20 on RHEL 9, 1.22 on Debian 12, 1.24 on
            // Ubuntu 24.04) and `http2 on;` needs 1.25.1. On 1.25.1+ the
            // listen flag only logs a deprecation warning and `nginx -t`
            // still passes, so one form serves every version without
            // plumbing the edge's Nginx version into rendering.
            out.push_str(&format!(
                "\nserver {{\n    listen {sp} ssl http2;\n    listen [::]:{sp} ssl http2;\n    server_name {names};\n{logs}\
                 \x20   ssl_certificate {crt};\n    ssl_certificate_key {key};\n\
                 \x20   ssl_protocols TLSv1.2 TLSv1.3;\n{hsts}{common}{loc}}}\n",
                loc = self.locations(),
            ));
        }

        out
    }

    /// The custom include file (always present, possibly empty).
    #[must_use]
    pub fn render_custom(&self) -> String {
        format!(
            "# Custom configuration for endpoint `{}` (edited in Orbyn Forge)\n{}\n",
            self.name,
            self.custom.trim_end()
        )
    }
}
