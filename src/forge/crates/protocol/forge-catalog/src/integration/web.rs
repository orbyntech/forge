//! Integration notes for web servers, proxies and certificates.

use super::*;

/// Integration notes for a package id in this group.
pub(super) fn integration(id: &str) -> Option<Integration> {
    Some(match id {
        "nginx" => Integration {
            role: "The web server and reverse proxy behind Ingress. Forge writes its sites and global settings; you rarely edit Nginx by hand.",
            exports: &[
                Export { name: "FORGE_PKG_NGINX_BIN", meaning: "Path of nginx", secret: false },
                Export {
                    name: "FORGE_PKG_NGINX_SITES_DIR",
                    meaning: "Directory of Forge-managed sites",
                    secret: false,
                },
            ],
            services: &["nginx"],
            paths: &[
                ("/etc/nginx/forge/sites", "one file per Ingress endpoint (managed)"),
                ("/etc/nginx/forge/custom", "your own snippets"),
                ("/etc/nginx/conf.d/forge-global.conf", "global settings from the cluster's ingress profile"),
            ],
            used_by: &[
                "Ingress: edge nodes, profiles (standalone, active-standby, active-active) and endpoints",
                "Cluster setup wizard",
            ],
            usage: &[
                "Install it on the nodes that receive traffic, or let the cluster wizard do it.",
                "Configure layouts in Ingress → Profile and domains in Ingress → Endpoints.",
                "Every change is tested with nginx -t and rolled back if it fails.",
            ],
        },
        "keepalived" => Integration {
            role: "VRRP failover: moves a virtual IP between Nginx edges so clients keep one address when an edge fails.",
            exports: &[Export { name: "FORGE_PKG_KEEPALIVED_VIP", meaning: "The virtual IP", secret: false }],
            services: &["keepalived"],
            paths: &[("/etc/keepalived/keepalived.conf", "rendered from the ingress profile")],
            used_by: &["Ingress profiles: active-standby and active-active with VRRP"],
            usage: &["Choose VRRP failover in Ingress → Profile; Forge installs and configures it on the edges."],
        },
        "certbot" => Integration {
            role: "Let's Encrypt certificates for Ingress endpoints that request automatic TLS.",
            exports: &[Export { name: "FORGE_PKG_CERTBOT_BIN", meaning: "Path of certbot", secret: false }],
            services: &["certbot.timer (renewal)"],
            paths: &[
                ("/etc/letsencrypt", "certificates and renewal configuration"),
                ("/etc/letsencrypt/renewal-hooks/deploy/forge-nginx-reload.sh", "reloads Nginx after a renewal"),
            ],
            used_by: &["Ingress endpoints with Let's Encrypt TLS"],
            usage: &[
                "Install it on every edge, then choose Let's Encrypt on an endpoint; renewals run on the node and reload Nginx.",
                "With several edges, each issues its own certificate; challenges are shared between the edges.",
            ],
        },
        "apache" => Integration {
            role: "Apache HTTP Server for sites and apps that need it (PHP via mod_php, .htaccess). Put it behind Forge's Nginx edge with a node target.",
            exports: &[Export { name: "FORGE_PKG_APACHE_PORT", meaning: "Port", secret: false }],
            services: &["apache2 / httpd"],
            paths: &[("/etc/apache2", "configuration (Debian)"), ("/etc/httpd", "configuration (RHEL)")],
            used_by: &["Ingress endpoints → node target"],
            usage: SERVICE_USAGE,
        },
        "haproxy" => Integration {
            role: "HAProxy load balancer with a configuration you manage; Forge keeps it installed and updated.",
            exports: &[Export { name: "FORGE_PKG_HAPROXY_CONFIG", meaning: "Configuration file", secret: false }],
            services: &["haproxy"],
            paths: &[("/etc/haproxy/haproxy.cfg", "configuration (yours)")],
            used_by: &["Updates"],
            usage: SERVICE_USAGE,
        },
        "caddy" => Integration {
            role: "Caddy web server with automatic HTTPS, for nodes that serve sites without Forge's Nginx edge.",
            exports: &[
                Export { name: "FORGE_PKG_CADDY_PORT", meaning: "Port of the default site", secret: false },
                Export { name: "FORGE_PKG_CADDY_CONFIG", meaning: "Caddyfile", secret: false },
            ],
            services: &["caddy"],
            paths: &[("/etc/caddy/Caddyfile", "configuration (yours)")],
            used_by: &["Updates"],
            usage: SERVICE_USAGE,
        },
        "tomcat" => Integration {
            role: "Tomcat servlet container for Java web services (WAR files).",
            exports: &[
                Export { name: "FORGE_PKG_TOMCAT_PORT", meaning: "HTTP port", secret: false },
                Export { name: "FORGE_PKG_TOMCAT_WEBAPPS", meaning: "Deploy WAR files here", secret: false },
            ],
            services: &["tomcat10 / tomcat"],
            paths: &[("/etc/tomcat10", "configuration (Debian)"), ("/etc/tomcat", "configuration (RHEL)")],
            used_by: &["Ingress endpoints → node target"],
            usage: SERVICE_USAGE,
        },
        _ => return None,
    })
}
