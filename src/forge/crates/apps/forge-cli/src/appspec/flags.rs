//! The definition flags of `create` and `update` and their value enums.

use clap::{Args, ValueEnum};

/// What a service runs as.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtime {
    /// A native system service (systemd unit or Windows service) from a command.
    Systemd,
    /// A container from an image.
    Container,
}

impl Runtime {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Systemd => "systemd",
            Self::Container => "container",
        }
    }
}

/// The definition fields `create` and `update` take as flags.
#[derive(Args, Debug, Default, Clone)]
pub struct AppFlags {
    /// What runs: systemd (native, from --command) or container (from --image).
    #[arg(long, value_enum)]
    pub runtime: Option<Runtime>,
    /// Container image, such as `nginx:1.27` (containers only).
    #[arg(long)]
    pub image: Option<String>,
    /// The command to run (a container: instead of the image's command).
    #[arg(long)]
    pub command: Option<String>,
    /// Container port mapping `[IP:]HOST:CONTAINER[/tcp|udp]`; repeat for
    /// more. Given at all, the flags replace the whole list; `--port ''`
    /// clears it.
    #[arg(long = "port", value_name = "PORT")]
    pub ports: Vec<String>,
    /// A variable `KEY=VALUE`; repeat for more. Sets or replaces that
    /// variable and keeps the others.
    #[arg(long = "env", value_name = "KEY=VALUE")]
    pub env: Vec<String>,
    /// A plain (readable) variable `KEY=VALUE`, even when its name looks
    /// like a secret's (`--env` seals a new variable such as `API_KEY`);
    /// repeat for more.
    #[arg(long = "plain-env", value_name = "KEY=VALUE")]
    pub plain_env: Vec<String>,
    /// A secret variable. `KEY` reads its value from stdin (several: one
    /// `KEY=VALUE` line each); `KEY=@FILE` reads it from a file. A value on
    /// the command line is refused.
    #[arg(long = "secret-env", value_name = "KEY[=@FILE]")]
    pub secret_env: Vec<String>,
    /// TCP port a native service listens on (its default health check).
    #[arg(long)]
    pub listen_port: Option<u16>,
    /// Container volume `HOST_PATH:CONTAINER_PATH[:ro]`; repeat for more.
    /// Given at all, the flags replace the whole list; `--volume ''` clears it.
    #[arg(long = "volume", value_name = "VOLUME")]
    pub volumes: Vec<String>,
    /// Restart it when it stops: true or false (the server's default is true).
    #[arg(long, value_name = "BOOL")]
    pub restart: Option<bool>,
    /// Restart policy: no, always, unless-stopped or on-failure.
    #[arg(long, value_enum, value_name = "POLICY")]
    pub restart_policy: Option<RestartPolicy>,
    /// With `--restart-policy on-failure`: give up after N restarts (0 = never).
    #[arg(long, value_name = "N")]
    pub restart_max_attempts: Option<u32>,
    /// Seconds a container may take to stop before Docker kills it (0: Docker's 10).
    #[arg(long, value_name = "SECS", value_parser = clap::value_parser!(u32).range(0..=i64::from(forge_catalog::apps::MAX_STOP_TIMEOUT_SECS)))]
    pub stop_timeout: Option<u32>,
    /// Kernel capability to add, such as NET_ADMIN (deploying needs
    /// stack.privileged); repeat for more. Given at all, replaces the list.
    #[arg(long = "cap-add", value_name = "CAP")]
    pub cap_add: Vec<String>,
    /// Kernel capability to drop (`ALL` for every one); repeat for more.
    #[arg(long = "cap-drop", value_name = "CAP")]
    pub cap_drop: Vec<String>,
    /// DNS server address for the container; repeat for more.
    #[arg(long = "dns", value_name = "IP")]
    pub dns: Vec<String>,
    /// tmpfs mount `PATH[:SIZE_MB]`; repeat for more.
    #[arg(long = "tmpfs", value_name = "PATH[:SIZE_MB]")]
    pub tmpfs: Vec<String>,
    /// Run Docker's init as PID 1; `--init` alone means true, `--init false` turns it off.
    #[arg(long, value_name = "BOOL", num_args = 0..=1, default_missing_value = "true")]
    pub init: Option<bool>,
    /// Existing Docker network to connect to as well; repeat for more.
    #[arg(long = "network", value_name = "NAME")]
    pub networks: Vec<String>,
    /// A host name the container resolves, `NAME:IPV4` or
    /// `NAME:host-gateway` (the node itself); repeat for more. Given at all,
    /// replaces the list; `--add-host ''` clears it. `forge-node` already
    /// points at the node.
    #[arg(long = "add-host", value_name = "NAME:IP")]
    pub extra_hosts: Vec<String>,
    /// Mount credential vault item ITEM as a secret file, at TARGET
    /// (default `/run/secrets/<ITEM>`; a relative TARGET goes under
    /// `/run/secrets`); repeat for more. Only the name is sent, never a
    /// value. Given at all, `--secret` and `--config` replace the list.
    #[arg(long = "secret", value_name = "ITEM[:TARGET]")]
    pub secrets: Vec<String>,
    /// Mount credential vault item ITEM as a config file at TARGET (an
    /// absolute path, default `/<ITEM>`); repeat for more.
    #[arg(long = "config", value_name = "ITEM[:TARGET]")]
    pub configs: Vec<String>,
    /// Port of the service's web console, for the console's **Open
    /// console** link; 0 removes the link.
    #[arg(long, value_name = "PORT")]
    pub console_port: Option<u16>,
    /// Path of the console page (default `/`).
    #[arg(long, value_name = "PATH")]
    pub console_path: Option<String>,
    /// Scheme of the console page: http (default) or https.
    #[arg(long, value_enum, value_name = "SCHEME")]
    pub console_scheme: Option<ConsoleScheme>,
    /// Have Forge put a managed log ingest key into the environment at
    /// deploy (`FORGE_LOG_KEY`, `OTEL_EXPORTER_OTLP_HEADERS`): true or false.
    #[arg(long, value_name = "BOOL")]
    pub inject_log_key: Option<bool>,
    /// Have nodes collect the service's console output (container output
    /// or systemd journal) and log files into Forge: true or false.
    #[arg(long, value_name = "BOOL")]
    pub collect_logs: Option<bool>,
    /// A log file the node tails for the service (absolute; `*` and `?` in
    /// the file name); repeat for more. Given at all, it replaces the list;
    /// `--log-file ''` clears it.
    #[arg(long = "log-file", value_name = "PATH")]
    pub log_files: Vec<String>,
}

/// The scheme of `--console-scheme`.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleScheme {
    Http,
    Https,
}

impl ConsoleScheme {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }
}

/// A restart policy (`--restart-policy`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartPolicy {
    No,
    Always,
    UnlessStopped,
    OnFailure,
}

impl RestartPolicy {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Always => "always",
            Self::UnlessStopped => "unless-stopped",
            Self::OnFailure => "on-failure",
        }
    }
}

impl AppFlags {
    /// Whether any definition flag was given.
    pub fn any(&self) -> bool {
        self.runtime.is_some()
            || self.image.is_some()
            || self.command.is_some()
            || !self.ports.is_empty()
            || !self.env.is_empty()
            || !self.plain_env.is_empty()
            || !self.secret_env.is_empty()
            || self.listen_port.is_some()
            || !self.volumes.is_empty()
            || self.restart.is_some()
            || self.restart_policy.is_some()
            || self.restart_max_attempts.is_some()
            || self.stop_timeout.is_some()
            || !self.cap_add.is_empty()
            || !self.cap_drop.is_empty()
            || !self.dns.is_empty()
            || !self.tmpfs.is_empty()
            || self.init.is_some()
            || !self.networks.is_empty()
            || !self.extra_hosts.is_empty()
            || !self.secrets.is_empty()
            || !self.configs.is_empty()
            || self.console_port.is_some()
            || self.console_path.is_some()
            || self.console_scheme.is_some()
            || self.inject_log_key.is_some()
            || self.collect_logs.is_some()
            || !self.log_files.is_empty()
    }
}
