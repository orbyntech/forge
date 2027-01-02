//! The health policy model: checks, probes and their limits.

use serde::{Deserialize, Serialize};

use super::workload_host;

/// The app command action that carries an [`ApplySpec`] to a node.
pub const APPLY_ACTION: &str = "health";
/// Most checks per purpose.
pub const MAX_CHECKS: usize = 10;
/// Longest shell script, in bytes.
pub const MAX_SCRIPT: usize = 16 * 1024;
/// Most exec arguments.
pub const MAX_ARGS: usize = 64;
/// Most HTTP headers per check.
pub const MAX_HEADERS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthPolicy {
    /// Forge's default checks (D-085): liveness = the systemd unit is active
    /// (plus a TCP connect to the app's port, if it declares one) or the
    /// container is running (plus its image HEALTHCHECK, else TCP on the
    /// published port); readiness = liveness unless readiness checks are
    /// configured. On unless turned off.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub default_checks: bool,
    /// Gate readiness and liveness until the instance started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub startup: Vec<Check>,
    /// Can the instance take traffic now? All required checks must pass.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readiness: Vec<Check>,
    /// Is the instance working rather than stuck? Report-only in v1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub liveness: Vec<Check>,
}

impl Default for HealthPolicy {
    fn default() -> Self {
        Self { default_checks: true, startup: Vec::new(), readiness: Vec::new(), liveness: Vec::new() }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
const fn is_true(b: &bool) -> bool {
    *b
}

/// Which section a check is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Startup,
    Readiness,
    Liveness,
}

impl Purpose {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Purpose::Startup => "startup",
            Purpose::Readiness => "readiness",
            Purpose::Liveness => "liveness",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Lowercase letters, digits and dashes; unique per purpose.
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Readiness only: an optional check that fails shows "degraded"
    /// instead of making the instance unready.
    #[serde(default = "yes")]
    pub required: bool,
    pub probe: Probe,
    #[serde(default = "ten")]
    pub period_secs: u32,
    #[serde(default = "two")]
    pub timeout_secs: u32,
    #[serde(default)]
    pub initial_delay_secs: u32,
    /// Consecutive failures before the state turns failing.
    #[serde(default = "three")]
    pub failure_threshold: u32,
    /// Consecutive successes before it turns passing (startup and
    /// liveness: always 1).
    #[serde(default = "one")]
    pub success_threshold: u32,
}

impl Check {
    /// An enabled, required check with the default timing.
    #[must_use]
    pub fn new(name: impl Into<String>, probe: Probe) -> Self {
        Self {
            name: name.into(),
            enabled: yes(),
            required: yes(),
            probe,
            period_secs: ten(),
            timeout_secs: two(),
            initial_delay_secs: 0,
            failure_threshold: three(),
            success_threshold: one(),
        }
    }
}

const fn yes() -> bool {
    true
}
const fn ten() -> u32 {
    10
}
const fn two() -> u32 {
    2
}
const fn three() -> u32 {
    3
}
const fn one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Probe {
    Http(HttpProbe),
    Tcp(TcpProbe),
    /// A program and its arguments, no shell.
    Exec(ExecProbe),
    /// A script run by an explicit interpreter.
    Shell(ShellProbe),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    #[default]
    Http,
    Https,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    #[default]
    Get,
    Head,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpProbe {
    #[serde(default)]
    pub scheme: Scheme,
    /// Empty: the workload itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,
    /// Required to probe any host other than the workload.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_remote_host: bool,
    pub port: u16,
    #[serde(default = "root_path")]
    pub path: String,
    #[serde(default)]
    pub method: Method,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
    /// Accepted status codes as ranges; default 200–299.
    #[serde(default = "ok_statuses")]
    pub expected_statuses: Vec<StatusRange>,
    /// HTTPS: verify the certificate and host name (default on).
    #[serde(default = "yes")]
    pub tls_verify: bool,
    /// HTTPS: the name to verify and send as SNI, when it differs from `host`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server_name: String,
}

impl HttpProbe {
    /// A plain HTTP `GET` of the workload; any 2xx answer passes.
    #[must_use]
    pub fn get(port: u16, path: String) -> Self {
        Self {
            scheme: Scheme::Http,
            host: String::new(),
            allow_remote_host: false,
            port,
            path,
            method: Method::Get,
            headers: Vec::new(),
            expected_statuses: ok_statuses(),
            tls_verify: yes(),
            server_name: String::new(),
        }
    }
}

fn root_path() -> String {
    "/".into()
}

fn ok_statuses() -> Vec<StatusRange> {
    vec![StatusRange { from: 200, to: 299 }]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusRange {
    pub from: u16,
    pub to: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub name: String,
    /// A plain value; refused for sensitive headers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// A vault reference, `vault:<id>`, resolved on the node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TcpProbe {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_remote_host: bool,
    pub port: u16,
}

impl TcpProbe {
    /// A connection to this port of the workload.
    #[must_use]
    pub const fn new(port: u16) -> Self {
        Self { host: String::new(), allow_remote_host: false, port }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecProbe {
    /// Program first, then its arguments. Never passed to a shell.
    pub argv: Vec<String>,
    #[serde(default = "zero_exit")]
    pub expected_exit_codes: Vec<i32>,
    /// Report the end of a failed run's output with the result. Off by
    /// default: a command can print secrets, and the detail is stored and
    /// shown in the console.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_output: bool,
}

fn zero_exit() -> Vec<i32> {
    vec![0]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interpreter {
    #[default]
    Sh,
    Bash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellProbe {
    #[serde(default)]
    pub interpreter: Interpreter,
    pub script: String,
    #[serde(default = "zero_exit")]
    pub expected_exit_codes: Vec<i32>,
    /// Report the end of a failed run's output with the result (see
    /// [`ExecProbe::show_output`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_output: bool,
}

impl HttpProbe {
    /// Whether a header takes its value from the vault.
    #[must_use]
    pub fn has_secret(&self) -> bool {
        self.headers.iter().any(|h| h.secret.is_some())
    }

    /// Whether the target is the workload itself by its spelling: no host,
    /// `localhost`, or a loopback address.
    #[must_use]
    pub fn targets_workload(&self) -> bool {
        workload_host(&self.host)
    }

    /// HTTPS with certificate verification: the only way a vault value may
    /// leave the node.
    #[must_use]
    pub fn verified_tls(&self) -> bool {
        self.scheme == Scheme::Https && self.tls_verify
    }
}
