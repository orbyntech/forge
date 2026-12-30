//! Log formats and the paths a site uses on the node.

use super::*;

impl SiteSpec {
    /// Per-site log formats (`http {}` level). Named after the site, so they
    /// never clash with the profile's `forge_traffic` (nginx refuses a
    /// duplicate `log_format` name) or with another site's.
    pub(crate) fn log_formats(&self) -> String {
        let up = self.upstream_name();
        let mut o = format!("log_format {up}_traffic {};\n", crate::ingress::TRAFFIC_LOG_FORMAT);
        let request = self.logged_request(&mut o);

        if self.access_log == "json" {
            // Only the `request` field: `$request_time` must stay.
            let json = crate::ingress::JSON_LOG_FORMAT
                .replace(r#""request":"$request""#, &format!(r#""request":"{request}""#));
            o.push_str(&format!("log_format {up}_json escape=json {json};\n"));
        } else if self.access_log != "off" && self.access_log_query != QueryLogging::Full {
            o.push_str(&format!(
                "log_format {up}_combined '$remote_addr - $remote_user [$time_local] \"{request}\" $status \
                 $body_bytes_sent \"$http_referer\" \"$http_user_agent\"';\n"
            ));
        }

        o
    }

    /// The request line the access log writes, per `access_log_query`. For
    /// `masked`, adds the `map` chain to `o` that replaces the value of each
    /// secret key (first occurrence, case-insensitive) with `***`.
    pub(crate) fn logged_request(&self, o: &mut String) -> String {
        let up = self.upstream_name();

        match self.access_log_query {
            QueryLogging::Full => "$request".to_owned(),
            QueryLogging::Off => "$request_method $uri $server_protocol".to_owned(),
            QueryLogging::Masked => {
                let keys: Vec<&str> = SECRET_QUERY_KEYS
                    .iter()
                    .copied()
                    .chain(self.access_log_mask_keys.iter().map(String::as_str))
                    .collect();
                let mut from = "$args".to_owned();
                let mut n = 0;

                // Each pass masks the leftmost value of the key that is not
                // masked yet (`(?:.*?&)??` prefers the shortest prefix, and
                // `***` is skipped), so the first MASK_PASSES occurrences of a
                // key are masked, left to right.
                for k in &keys {
                    let key = k.replace('.', "[.]");

                    for _ in 0..MASK_PASSES {
                        let to = format!("${up}_q{n}");
                        o.push_str(&format!(
                            "map {from} {to} {{\n    \"~*^(?<a>(?:.*?&)??{key}=)(?![*]{{3}}(?:&|$))[^&]*(?<b>.*)$\" \"${{a}}***${{b}}\";\n    default {from};\n}}\n"
                        ));
                        from = to;
                        n += 1;
                    }
                }

                format!("$request_method $uri$is_args{from} $server_protocol")
            }
        }
    }

    /// Log lines for each `server` block. Server-level `access_log` replaces
    /// the inherited `http {}` ones, so each request is written once to the
    /// traffic log (also on edges with a profile) and once to the endpoint's
    /// own access log in the profile's format; errors go to its error log.
    pub(crate) fn log_lines(&self) -> String {
        let up = self.upstream_name();
        let mut o = format!("    access_log {} {up}_traffic;\n", crate::ingress::TRAFFIC_LOG);
        let own = self.access_log_path();

        match self.access_log.as_str() {
            "off" => {}
            "json" => o.push_str(&format!("    access_log {own} {up}_json;\n")),
            _ if self.access_log_query != QueryLogging::Full => {
                o.push_str(&format!("    access_log {own} {up}_combined;\n"));
            }
            _ => o.push_str(&format!("    access_log {own} combined;\n")),
        }

        o.push_str(&format!("    error_log {};\n", self.error_log_path()));

        o
    }

    /// The managed site config file.
    #[must_use]
    pub fn site_path(&self) -> String {
        format!("{SITES_DIR}/{}.conf", self.name)
    }

    /// The custom config snippet file.
    #[must_use]
    pub fn custom_path(&self) -> String {
        format!("{CUSTOM_DIR}/{}.conf", self.name)
    }

    /// The managed `htpasswd` file of the endpoint's basic authentication.
    #[must_use]
    pub fn htpasswd_path(&self) -> String {
        format!("{HTPASSWD_DIR}/{}", self.name)
    }

    /// The managed page shown when the app does not answer.
    #[must_use]
    pub fn page_path(&self) -> String {
        format!("{PAGES_DIR}/{}.html", self.name)
    }

    /// The content of that page; `None` when the endpoint shows none.
    #[must_use]
    pub fn page(&self) -> Option<String> {
        self.shows_page()
            .then(|| self.unavailable.as_ref().map_or_else(|| UnavailablePage::default().render(), |p| p.render()))
    }

    /// Whether the endpoint has a page of its own for 502, 503 and 504.
    pub(crate) fn shows_page(&self) -> bool {
        self.maintenance || self.unavailable.is_some()
    }

    /// The endpoint's proxy cache directory.
    #[must_use]
    pub fn cache_path(&self) -> String {
        format!("{CACHE_DIR}/{}", self.name)
    }

    /// The endpoint's access log.
    #[must_use]
    pub fn access_log_path(&self) -> String {
        format!("{LOG_DIR}/{}.access.log", self.name)
    }

    /// The endpoint's error log.
    #[must_use]
    pub fn error_log_path(&self) -> String {
        format!("{LOG_DIR}/{}.error.log", self.name)
    }

    /// The Let's Encrypt directory of the endpoint's first domain.
    #[must_use]
    pub fn cert_dir(&self) -> String {
        format!("/etc/letsencrypt/live/{}", self.domains[0].trim_start_matches("*."))
    }

    /// `(certificate chain, private key)` paths on the edge.
    #[must_use]
    pub fn cert_files(&self) -> (String, String) {
        match self.tls {
            Tls::Uploaded => (format!("{TLS_DIR}/{}.crt", self.name), format!("{TLS_DIR}/{}.key", self.name)),
            _ => {
                let dir = self.cert_dir();
                (format!("{dir}/fullchain.pem"), format!("{dir}/privkey.pem"))
            }
        }
    }

    /// Every directory a static route serves (the default rule's and the
    /// path rules'); the control plane checks each one.
    #[must_use]
    pub fn static_roots(&self) -> Vec<&str> {
        let default = (self.kind == RuleKind::Static).then_some(self.static_root.as_ref()).flatten();
        default
            .into_iter()
            .chain(self.rules.iter().filter(|r| r.kind == RuleKind::Static).filter_map(|r| r.static_root.as_ref()))
            .map(|s| s.root.as_str())
            .collect()
    }

    pub(crate) fn upstream_name(&self) -> String {
        format!("forge_{}", self.name.replace('-', "_"))
    }
}
