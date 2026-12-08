//! Integration notes for language runtimes.

use super::*;

/// Integration notes for a package id in this group.
pub(super) fn integration(id: &str) -> Option<Integration> {
    Some(match id {
        "python" => Integration {
            role: "The system Python 3 with venv and pip, for services and jobs written in Python (Django, FastAPI, Flask, workers, scripts).",
            exports: &[Export { name: "FORGE_PKG_PYTHON_BIN", meaning: "Path of python3", secret: false }],
            services: &[],
            paths: &[
                ("/usr/bin/python3", "interpreter"),
                ("/srv/forge/apps/<ns>/<app>/venv", "create a venv per app here"),
            ],
            used_by: &["Services → runtime dependencies"],
            usage: RUNTIME_USAGE,
        },
        "nodejs" => Integration {
            role: "Node.js from NodeSource for JavaScript and TypeScript services (Express, Next.js server, workers).",
            exports: &[Export { name: "FORGE_PKG_NODEJS_BIN", meaning: "Path of node", secret: false }],
            services: &[],
            paths: &[("/usr/bin/node", "runtime"), ("/usr/bin/npm", "package manager")],
            used_by: &["Services → runtime dependencies"],
            usage: RUNTIME_USAGE,
        },
        "java" => Integration {
            role: "Eclipse Temurin JDK for Spring Boot and other JVM services.",
            exports: &[
                Export {
                    name: "FORGE_PKG_JAVA_HOME",
                    meaning: "JDK home (the launcher sets JAVA_HOME from it)",
                    secret: false,
                },
                Export { name: "FORGE_PKG_JAVA_BIN", meaning: "Path of java", secret: false },
            ],
            services: &[],
            paths: &[("/usr/lib/jvm/temurin-<version>-jdk-<arch>", "JDK")],
            used_by: &["Services → runtime dependencies"],
            usage: RUNTIME_USAGE,
        },
        "dotnet" => Integration {
            role: ".NET from Microsoft: the ASP.NET Core runtime for web apps, the base runtime for workers, or the SDK to build on the node. Several versions install side by side.",
            exports: &[
                Export {
                    name: "FORGE_PKG_DOTNET_HOME",
                    meaning: "Install directory (the launcher sets DOTNET_ROOT)",
                    secret: false,
                },
                Export { name: "FORGE_PKG_DOTNET_BIN", meaning: "Path of dotnet", secret: false },
            ],
            services: &[],
            paths: &[
                ("/opt/forge/pkgs/dotnet/<version>", "runtime or SDK"),
                ("/usr/local/bin/dotnet", "link to the last installed version"),
            ],
            used_by: &["Services → runtime dependencies (choose runtime, ASP.NET Core or SDK)"],
            usage: RUNTIME_USAGE,
        },
        "go" => Integration {
            role: "The Go toolchain, to build Go services on the node. A compiled Go binary needs no runtime: choose None for it.",
            exports: &[
                Export { name: "FORGE_PKG_GO_HOME", meaning: "GOROOT (the launcher sets it)", secret: false },
                Export { name: "FORGE_PKG_GO_BIN", meaning: "Path of go", secret: false },
            ],
            services: &[],
            paths: &[("/opt/forge/pkgs/go/<version>", "toolchain")],
            used_by: &["Services → runtime dependencies"],
            usage: RUNTIME_USAGE,
        },
        "php" => Integration {
            role: "PHP-FPM for PHP services behind Nginx. Versions install side by side; each has its own FPM pool and socket.",
            exports: &[
                Export {
                    name: "FORGE_PKG_PHP_BIN_<v>",
                    meaning: "Path of php<version>, e.g. FORGE_PKG_PHP_BIN_8_3",
                    secret: false,
                },
                Export {
                    name: "FORGE_PKG_PHP_FPM_SOCKET_<v>",
                    meaning: "FPM socket for Nginx (fastcgi_pass unix:…)",
                    secret: false,
                },
            ],
            services: &["php<version>-fpm"],
            paths: &[("/etc/php/<version>/fpm", "FPM configuration"), ("/run/php/php<version>-fpm.sock", "FPM socket")],
            used_by: &[
                "Services → runtime dependencies (the chosen version answers to `php`)",
                "Ingress endpoints (custom block: fastcgi_pass to the socket)",
            ],
            usage: &[
                "Add PHP and its version under Runtime dependencies, or install it here for an Nginx site.",
                "For a site, point the endpoint's custom block at the FPM socket of that version.",
                "Extensions are a parameter: reinstall with a different list to change them.",
            ],
        },
        _ => return None,
    })
}
