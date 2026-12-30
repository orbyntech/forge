//! The command line: flags and subcommands.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "forge-server", version = forge_server::VERSION, about = "Orbyn Forge control plane")]
pub(crate) struct Cli {
    /// Path to forge.toml.
    #[arg(long, short, env = "FORGE_CONFIG", global = true)]
    pub(crate) config: Option<PathBuf>,
    /// Log as JSON lines.
    #[arg(long, global = true)]
    pub(crate) json_logs: bool,
    #[command(subcommand)]
    pub(crate) command: Option<Cmd>,
}

#[derive(Subcommand)]
pub(crate) enum Cmd {
    /// Runs the control plane (default).
    Serve,
    /// Creates the first platform administrator. The password is read from
    /// FORGE_ADMIN_PASSWORD or, if unset, from the first line of stdin.
    Init {
        /// Sign-in name (default `admin` when no email is given either).
        #[arg(long)]
        username: Option<String>,
        /// Optional email; it can also be added later in the console.
        #[arg(long)]
        email: Option<String>,
        #[arg(long, default_value = "Administrator")]
        name: String,
        /// The installer generated the password and saved it to
        /// `<data_dir>/initial-admin-password`; Forge deletes that file when
        /// the administrator changes their password.
        #[arg(long)]
        generated_password: bool,
    },
    /// Recovery on the server host: removes a user's passkeys and
    /// authenticator app, revokes their API keys and signs out all their
    /// sessions, so they can sign in with their password and enroll again.
    /// Audited.
    ResetMfa {
        /// Username or email.
        login: String,
    },
    /// Recovery on the server host: sets a new password for a user who lost
    /// theirs, under the normal password policy, and signs out all their
    /// sessions. The password never comes from an argument: `--generate`
    /// prints a new one once, `--password-stdin` reads the first line of
    /// stdin. Works whether or not the server is running. Audited.
    #[command(group(clap::ArgGroup::new("source").required(true).args(["generate", "password_stdin"])))]
    ResetPassword {
        /// Username or email.
        login: String,
        /// Generate a strong random password and print it once.
        #[arg(long)]
        generate: bool,
        /// Read the new password from the first line of stdin.
        #[arg(long)]
        password_stdin: bool,
        /// Also delete the user's API keys (for a compromised account).
        #[arg(long)]
        revoke_api_keys: bool,
    },
    /// Prints the effective configuration.
    Config,
    /// Whether MFA is required on this server: `status`, `on` or `off`.
    /// Edits `[security] require_mfa` in forge.toml and clears the setting
    /// made in the console; restart to apply.
    Mfa {
        #[arg(value_enum, default_value = "status")]
        action: MfaAction,
    },
    /// Whether API keys and service-account tokens marked elevated may run
    /// MFA-guarded actions: `status`, `on` or `off`. Edits `[security]
    /// allow_elevated_tokens` in forge.toml; restart to apply.
    ElevatedTokens {
        #[arg(value_enum, default_value = "status")]
        action: MfaAction,
    },
    /// The public address people use in links (alert emails, webhooks,
    /// approvals): `get`, `set <url>` or `clear`. Stored in the database,
    /// like the console's Settings page; `clear` falls back to `public_url`.
    /// Audited as system:forge. Restart a running server to apply it there.
    PublicAddress {
        #[command(subcommand)]
        action: AddressAction,
    },
    /// The SMTP server Forge sends account mail through (password reset
    /// links and notices): `get`, `set`, `clear` or `test --to <address>`.
    /// Stored in the database, like the console's Settings page; a running
    /// server uses a change at once. Audited as system:forge.
    SystemEmail {
        #[command(subcommand)]
        action: SystemEmailAction,
    },
    /// The hosts the console answers on (D-167): `get`, `set <pattern>...`
    /// or `clear` (back to `*`, any host). Patterns: `*`, a host name or
    /// IP, or `*.example.com`. Other hosts get 421. Audited as
    /// system:forge. Restart a running server to apply it there.
    AllowedHosts {
        #[command(subcommand)]
        action: HostsAction,
    },
    /// The control-plane key agents pin (D-167): `show` the current and
    /// next fingerprints, `list` the keys and which agents have them, or
    /// `rotate` (once agents have the next key; `--now` at once). Audited
    /// as system:forge. A running server applies a rotation within a minute.
    #[command(subcommand)]
    AgentKey(AgentKeyCmd),
    /// Exits non-zero when the database has applied migrations this binary
    /// does not know (it is older than the database). Used by the
    /// self-update dry run; never changes the database.
    CheckMigrations,
    /// Recovery of the audit log after a restore or a lost key.
    #[command(subcommand)]
    Audit(AuditCmd),
    /// The operational database: test it, create it, show the configuration.
    #[command(subcommand)]
    Db(DbCmd),
    /// The embedded analytics engine: install its binary.
    #[command(subcommand)]
    Analytics(AnalyticsCmd),
    /// Creates an enrollment token for a node on this host (installer use).
    /// Creates the cluster if it is missing. Prints only the token on
    /// stdout. Run as root on the server host; audited as system:forge.
    EnrollToken {
        /// Cluster the node joins (created if missing).
        #[arg(long)]
        cluster: String,
        /// Expected host name of the node.
        #[arg(long)]
        hostname: String,
        /// Validity in minutes (1-1440).
        #[arg(long, default_value_t = 15)]
        ttl_minutes: u32,
    },
    /// Release signing (CI): `keygen` prints a new key pair; `sign <file>`
    /// prints the base64 signature of a file (key in FORGE_RELEASE_KEY).
    #[command(subcommand)]
    Release(ReleaseCmd),
}

#[derive(Subcommand)]
pub(crate) enum AnalyticsCmd {
    /// Copies the engine binary to `<data_dir>/analytics/bin/clickhouse`
    /// after checking its SHA-256. Restart forge-server to start it.
    Install {
        /// The downloaded engine binary.
        #[arg(long)]
        binary: PathBuf,
        /// Its expected SHA-256 (hex), from the release feed's SHA256SUMS.
        #[arg(long)]
        sha256: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum DbCmd {
    /// Tests the connection and reports what the database holds (missing,
    /// empty, Forge, newer Forge or other tables). Exits 0 when Forge can
    /// use it, 4 when it cannot. Never changes anything unless `--create`.
    Check {
        /// Create the PostgreSQL database when it is missing.
        #[arg(long)]
        create: bool,
        /// Accept a database that also holds tables that are not Forge's.
        #[arg(long)]
        allow_shared: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Prints the operational and analytics database settings (no passwords).
    Show,
    /// Rewrites the SQLite database without its free room, which gives that
    /// room back to the disk. Stop Forge first; the disk needs room for two
    /// more copies of the data meanwhile.
    Compact,
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum MfaAction {
    Status,
    On,
    Off,
}

#[derive(Subcommand)]
pub(crate) enum AuditCmd {
    /// After restoring an older database: sets the checkpoint files aside
    /// and starts new ones, so the log is checked from here on. Only do this
    /// when you know why entries are missing. Audited.
    Accept,
    /// When `keys/audit.key` is lost and in no backup: makes a new signing
    /// key so the server starts again. The entries so far can no longer be
    /// verified. Audited.
    NewKey,
}

#[derive(Subcommand)]
pub(crate) enum AddressAction {
    /// Prints the address links use and where it comes from.
    Get,
    /// Sets it: an absolute http(s) origin such as https://forge.example.com.
    Set { url: String },
    /// Removes the setting; links use `public_url` from forge.toml.
    Clear,
}

#[derive(Subcommand)]
pub(crate) enum SystemEmailAction {
    /// Prints the SMTP settings (never the password).
    Get,
    /// Sets the SMTP server. With `--username`, give the password with
    /// `--password-stdin`; without it, the stored password is kept for the
    /// same server, port, TLS mode and user.
    Set {
        /// SMTP server host name or IP address.
        #[arg(long)]
        host: String,
        /// Port; default 587 for starttls, 465 for tls, 25 for none.
        #[arg(long)]
        port: Option<u16>,
        /// `starttls`, `tls` (implicit TLS) or `none`.
        #[arg(long, default_value = "starttls")]
        tls: String,
        /// SMTP user name; leave it out to send without authentication.
        #[arg(long)]
        username: Option<String>,
        /// Read the SMTP password from the first line of stdin.
        #[arg(long)]
        password_stdin: bool,
        /// Sender: `forge@example.com` or `Forge <forge@example.com>`.
        #[arg(long)]
        from: String,
        /// Put before every subject (`[forge]`).
        #[arg(long)]
        subject_prefix: Option<String>,
    },
    /// Removes the settings: no account mail, no password reset by email.
    Clear,
    /// Sends a test message now and prints the SMTP result.
    Test {
        /// Recipient.
        #[arg(long)]
        to: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum HostsAction {
    /// Prints the allowed host patterns.
    Get,
    /// Replaces the list, for example `forge.example.com 192.0.2.1`.
    Set {
        #[arg(required = true)]
        hosts: Vec<String>,
    },
    /// Allows any host again (`*`).
    Clear,
}

#[derive(Subcommand)]
pub(crate) enum AgentKeyCmd {
    /// Prints the current and next key fingerprints and the rotation status.
    Show,
    /// Lists the keys and, per agent, which of them it has pinned.
    List,
    /// Switches to the next key once the grace period has passed and every
    /// online agent has it; with `--now`, at once (agents without the next
    /// key then need `forge-agent pins add`). With `--now --revoke`, the
    /// old keys are revoked: agents unpin them at once and never pin them
    /// again (use it when a key may have leaked).
    Rotate {
        #[arg(long)]
        now: bool,
        #[arg(long, requires = "now")]
        revoke: bool,
        /// With --revoke: brand-new keys, never announced, to pin on every
        /// node by hand (after a compromise of the key store or database).
        #[arg(long, requires = "revoke")]
        fresh: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum ReleaseCmd {
    /// New Ed25519 key: the private key (keep secret) and the public key.
    Keygen,
    /// Signs a file (e.g. SHA256SUMS) with FORGE_RELEASE_KEY.
    Sign { file: PathBuf },
    /// Prints the public key of FORGE_RELEASE_KEY.
    Pubkey,
}
