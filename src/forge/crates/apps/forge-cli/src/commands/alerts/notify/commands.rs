//! The clap command and argument definitions.

use clap::{Args, Subcommand};

use crate::out::{self};

use super::*;

/// The channel fields `create` and `update` take as flags.
#[derive(Args, Debug, Default, Clone)]
pub struct ChannelFlags {
    /// Name, 1 to 80 characters (required to create).
    #[arg(long)]
    pub name: Option<String>,
    /// What the receiver understands (required to create).
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// The target URL, read from a file (`@FILE`) or from stdin (`@-`); a
    /// URL on the command line is refused. Required to create; without it
    /// an update keeps the stored URL.
    #[arg(long, value_name = "@FILE")]
    pub url: Option<String>,
    /// Vault item (id or name) whose password signs webhook bodies.
    #[arg(long, value_name = "ITEM", conflicts_with = "no_secret_item")]
    pub secret_item: Option<String>,
    /// Stop signing: remove the stored secret item.
    #[arg(long)]
    pub no_secret_item: bool,
    /// Turn the channel on (the default for a new one).
    #[arg(long, conflicts_with = "disabled")]
    pub enabled: bool,
    /// Turn the channel off: nothing is sent to it.
    #[arg(long)]
    pub disabled: bool,
    #[command(flatten)]
    pub email: EmailFlags,
}

/// The SMTP settings of an email channel (`--kind email`).
#[derive(Args, Debug, Default, Clone)]
pub struct EmailFlags {
    /// SMTP server host name or IP address (required for a new email channel).
    #[arg(long, value_name = "HOST")]
    pub smtp_host: Option<String>,
    /// SMTP port (default: 587 for starttls, 465 for tls, 25 for none).
    #[arg(long, value_name = "PORT")]
    pub smtp_port: Option<u16>,
    /// How the connection is protected (default for a new channel: starttls).
    #[arg(long, value_enum)]
    pub tls: Option<TlsMode>,
    /// SMTP user name; needs --smtp-password the first time.
    #[arg(long, value_name = "USER", conflicts_with = "no_smtp_user")]
    pub smtp_user: Option<String>,
    /// Send without authentication: removes the stored user name and password.
    #[arg(long, conflicts_with = "smtp_password")]
    pub no_smtp_user: bool,
    /// The SMTP password, read from a file (`@FILE`) or stdin (`@-`); a
    /// password on the command line is refused.
    #[arg(long, value_name = "@FILE")]
    pub smtp_password: Option<String>,
    /// Sender address: `forge@example.com` or `Forge <forge@example.com>`.
    #[arg(long, value_name = "ADDRESS")]
    pub from: Option<String>,
    /// A recipient; repeat for up to 20. Given at all, the flags replace the
    /// whole list.
    #[arg(long = "to", value_name = "ADDRESS")]
    pub to: Vec<String>,
    /// Put before every subject, up to 40 characters; `""` removes it.
    #[arg(long, value_name = "TEXT")]
    pub subject_prefix: Option<String>,
}

impl EmailFlags {
    pub(crate) fn any(&self) -> bool {
        self.smtp_host.is_some()
            || self.smtp_port.is_some()
            || self.tls.is_some()
            || self.smtp_user.is_some()
            || self.no_smtp_user
            || self.smtp_password.is_some()
            || self.from.is_some()
            || !self.to.is_empty()
            || self.subject_prefix.is_some()
    }
}

impl ChannelFlags {
    pub(crate) fn any(&self) -> bool {
        self.name.is_some()
            || self.kind.is_some()
            || self.url.is_some()
            || self.secret_item.is_some()
            || self.no_secret_item
            || self.enabled
            || self.disabled
            || self.email.any()
    }
}

#[derive(Subcommand, Debug)]
pub enum ChannelsCmd {
    /// Notification channels, by name. The URL is never shown, only its host.
    List {
        /// Only this workspace's channels (id).
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One channel.
    #[command(alias = "get")]
    Show {
        /// The channel (id or name).
        channel: String,
    },
    /// Create a channel. The URL comes from a file or stdin.
    Create {
        #[command(flatten)]
        flags: ChannelFlags,
    },
    /// Change a channel: only what the flags name; the rest stays.
    Update {
        /// The channel (id or name).
        channel: String,
        #[command(flatten)]
        flags: ChannelFlags,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Delete a channel that no policy uses. Its delivery history stays.
    Delete {
        /// The channel (id or name).
        channel: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Send a test message now and show what happened (exit 10 unless sent).
    Test {
        /// The channel (id or name).
        channel: String,
    },
}

/// The policy fields `create` and `update` take as flags.
#[derive(Args, Debug, Default, Clone)]
pub struct PolicyFlags {
    /// Name, 1 to 80 characters (required to create).
    #[arg(long)]
    pub name: Option<String>,
    /// Notify for alarms of this severity and worse (required to create).
    #[arg(long, value_enum)]
    pub min_severity: Option<Severity>,
    /// An alarm event to notify for; repeat for both (at least one to
    /// create). Given at all, the flags replace the whole list.
    #[arg(long = "event", value_enum, value_name = "EVENT")]
    pub events: Vec<Event>,
    /// A channel to notify (id or name); repeat for up to 10 (at least one
    /// to create). Given at all, the flags replace the whole list.
    #[arg(long = "channel", value_name = "CHANNEL")]
    pub channels: Vec<String>,
    /// Only alarms of this rule (id); repeat for more. Given at all, the
    /// flags replace the whole list. Default: every rule.
    #[arg(long = "rule", value_name = "RULE", conflicts_with = "all_rules")]
    pub rules: Vec<String>,
    /// Alarms of every rule (removes the stored rule list).
    #[arg(long)]
    pub all_rules: bool,
    /// Only alarms on nodes or on services; `all` removes the limit.
    #[arg(long, value_enum)]
    pub scope: Option<ScopeKind>,
    /// A node (id, host name or name) or service (id) of --scope;
    /// repeat for more. Without any, the scope covers all of that kind.
    #[arg(long = "scope-id", value_name = "ID", requires = "scope")]
    pub scope_ids: Vec<String>,
    /// Remind this often while the alarm fires and nobody acknowledged it:
    /// a duration from 5m to 7d (`30m`, `4h`, `1d`), seconds, or `never`.
    #[arg(long, value_name = "DURATION")]
    pub repeat: Option<String>,
    /// Email this person (id, username or email) when they may see the
    /// alarm; repeat for up to 100. Given at all, the flags replace the
    /// whole list. Needs --email-channel (or one stored).
    #[arg(long = "email-user", value_name = "USER", conflicts_with = "no_email_recipients")]
    pub email_users: Vec<String>,
    /// Email everyone holding this role on the alarm's resource or an
    /// ancestor of it; repeat for up to 20. Given at all, the flags replace
    /// the whole list.
    #[arg(long = "email-role", value_enum, value_name = "ROLE", conflicts_with = "no_email_recipients")]
    pub email_roles: Vec<EmailRole>,
    /// The email channel (id or name) that sends to --email-user and
    /// --email-role.
    #[arg(long, value_name = "CHANNEL", conflicts_with = "no_email_recipients")]
    pub email_channel: Option<String>,
    /// Stop emailing people by user and role (removes the stored users,
    /// roles and email channel).
    #[arg(long)]
    pub no_email_recipients: bool,
    /// Turn the policy on (the default for a new one).
    #[arg(long, conflicts_with = "disabled")]
    pub enabled: bool,
    /// Turn the policy off: it notifies nobody.
    #[arg(long)]
    pub disabled: bool,
}

impl PolicyFlags {
    /// Whether the flags name people to email.
    pub(crate) fn people(&self) -> bool {
        !self.email_users.is_empty() || !self.email_roles.is_empty()
    }

    pub(crate) fn any(&self) -> bool {
        self.name.is_some()
            || self.min_severity.is_some()
            || !self.events.is_empty()
            || !self.channels.is_empty()
            || !self.rules.is_empty()
            || self.all_rules
            || self.scope.is_some()
            || self.repeat.is_some()
            || self.people()
            || self.email_channel.is_some()
            || self.no_email_recipients
            || self.enabled
            || self.disabled
    }
}

#[derive(Subcommand, Debug)]
pub enum PoliciesCmd {
    /// Notification policies, by name.
    List {
        /// Only this workspace's policies (id).
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One policy.
    #[command(alias = "get")]
    Show {
        /// The policy (id or name).
        policy: String,
    },
    /// Create a policy from flags.
    Create {
        #[command(flatten)]
        flags: PolicyFlags,
    },
    /// Change a policy: only what the flags name; the rest stays.
    Update {
        /// The policy (id or name).
        policy: String,
        #[command(flatten)]
        flags: PolicyFlags,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Delete a policy. Deliveries already planned are still sent.
    Delete {
        /// The policy (id or name).
        policy: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum DeliveriesCmd {
    /// Notification deliveries, newest first.
    List {
        /// Only this alarm's deliveries (alarm id).
        #[arg(long)]
        alarm: Option<String>,
        /// Only deliveries to this channel (id or name).
        #[arg(long)]
        channel: Option<String>,
        /// Only deliveries in this status.
        #[arg(long, value_enum)]
        status: Option<Status>,
        /// Only this workspace's deliveries (id).
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One delivery with its attempts.
    #[command(alias = "get")]
    Show {
        /// The delivery (id).
        id: String,
    },
    /// Send a failed delivery again: queues a new delivery for the same
    /// alarm event, policy and channel, and prints it.
    Retry {
        /// The failed delivery (id).
        id: String,
    },
}
