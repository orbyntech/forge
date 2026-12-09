//! Request bodies built from the flags.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::commands::tunnel::parse_lifetime;
use crate::error::{CliError, Exit, Result};

use super::*;

pub(crate) const NO_CHANNEL_CHANGE: &str = "pass what to change: --name, --kind, --url, --secret-item, --no-secret-item, --enabled, --disabled, or an email flag (--smtp-host, --smtp-port, --tls, --smtp-user, --no-smtp-user, --smtp-password, --from, --to, --subject-prefix)";
pub(crate) const NO_POLICY_CHANGE: &str = "pass what to change: --name, --min-severity, --event, --channel, --rule, --all-rules, --scope, --repeat, --email-user, --email-role, --email-channel, --no-email-recipients, --enabled or --disabled";
pub(crate) const NEW_CHANNEL_NEEDS: &str =
    "a new channel needs --name and --kind, then --url (webhook, slack) or --smtp-host, --from and --to (email)";

pub(crate) const fn yes() -> bool {
    true
}

/// The body of `POST|PUT /notification-channels`. Read back from a stored
/// channel, `url` is absent: the server never returns it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct ChannelBody {
    pub name: String,
    pub kind: Kind,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<EmailBody>,
}

// Written by hand: the derived form would print the URL.
impl std::fmt::Debug for ChannelBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelBody")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("enabled", &self.enabled)
            .field("url", &self.url.as_ref().map(|_| "<hidden>"))
            .field("secret_item", &self.secret_item)
            .field("email", &self.email)
            .finish()
    }
}

/// The `email` object of a channel body. Read back from a stored channel,
/// `password` is absent: the server never returns it (and the server keeps
/// the stored one while the user name stays).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct EmailBody {
    pub smtp_host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smtp_port: Option<u16>,
    #[serde(default)]
    pub tls: TlsMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    pub from: String,
    pub to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_prefix: Option<String>,
}

// Written by hand: the derived form would print the password.
impl std::fmt::Debug for EmailBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmailBody")
            .field("smtp_host", &self.smtp_host)
            .field("smtp_port", &self.smtp_port)
            .field("tls", &self.tls)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<hidden>"))
            .field("from", &self.from)
            .field("to", &self.to)
            .field("subject_prefix", &self.subject_prefix)
            .finish()
    }
}

pub(crate) const NEW_EMAIL_NEEDS: &str = "an email channel needs --smtp-host, --from and at least one --to";

/// The email settings to send: `stored` changed by the flags, or new ones.
/// `password` is what `--smtp-password` read.
pub(crate) fn email_body(stored: Option<EmailBody>, f: &EmailFlags, password: Option<String>) -> Result<EmailBody> {
    let mut e = match stored {
        Some(e) => e,
        None => match (&f.smtp_host, &f.from) {
            (Some(host), Some(from)) if !f.to.is_empty() => EmailBody {
                smtp_host: host.clone(),
                smtp_port: None,
                tls: TlsMode::default(),
                username: None,
                password: None,
                from: from.clone(),
                to: Vec::new(),
                subject_prefix: None,
            },
            _ => return Err(CliError::usage(NEW_EMAIL_NEEDS)),
        },
    };

    if let Some(h) = &f.smtp_host {
        e.smtp_host.clone_from(h);
    }

    if let Some(t) = f.tls {
        // A new mode without a new port takes the mode's usual port.
        if f.smtp_port.is_none() && t != e.tls {
            e.smtp_port = None;
        }

        e.tls = t;
    }

    if let Some(p) = f.smtp_port {
        e.smtp_port = Some(p);
    }

    if f.no_smtp_user {
        e.username = None;
    } else if let Some(u) = &f.smtp_user {
        e.username = Some(u.clone());
    }

    e.password = password;

    if e.password.is_some() && e.username.is_none() {
        return Err(CliError::usage("--smtp-password needs --smtp-user"));
    }

    if e.tls == TlsMode::None && e.username.is_some() {
        return Err(CliError::usage(
            "a password is never sent without TLS: use --tls starttls or --tls tls, or pass --no-smtp-user",
        ));
    }

    if let Some(from) = &f.from {
        e.from.clone_from(from);
    }

    if !f.to.is_empty() {
        e.to = dedup(&f.to);
    }

    if let Some(p) = &f.subject_prefix {
        e.subject_prefix = Some(p.trim().to_owned()).filter(|p| !p.is_empty());
    }

    Ok(e)
}

/// `--enabled` / `--disabled` as a change (`None`: neither was given).
pub(crate) const fn switch(enabled: bool, disabled: bool) -> Option<bool> {
    if disabled {
        Some(false)
    } else if enabled {
        Some(true)
    } else {
        None
    }
}

/// What `--url`, `--secret-item` and `--smtp-password` resolved to.
#[derive(Default)]
pub struct Resolved {
    pub url: Option<String>,
    pub secret_item: Option<String>,
    pub smtp_password: Option<String>,
}

/// The channel to send. `stored` is the channel being updated (`None`: a
/// new one).
pub fn channel_body(stored: Option<ChannelBody>, f: &ChannelFlags, r: Resolved) -> Result<ChannelBody> {
    let Resolved { url, secret_item, smtp_password } = r;

    let mut body = match stored {
        Some(b) => {
            if !f.any() {
                return Err(CliError::usage(NO_CHANNEL_CHANGE));
            }

            b
        }
        None => match (&f.name, f.kind, &url) {
            (Some(name), Some(Kind::Email), None) => ChannelBody {
                name: name.clone(),
                kind: Kind::Email,
                enabled: true,
                url: None,
                secret_item: None,
                email: None,
            },
            (Some(name), Some(kind), Some(_)) if kind != Kind::Email => {
                ChannelBody { name: name.clone(), kind, enabled: true, url: None, secret_item: None, email: None }
            }
            _ => return Err(CliError::usage(NEW_CHANNEL_NEEDS)),
        },
    };

    if let Some(n) = &f.name {
        body.name.clone_from(n);
    }

    if let Some(k) = f.kind {
        body.kind = k;
    }

    if let Some(on) = switch(f.enabled, f.disabled) {
        body.enabled = on;
    }

    // Absent: the server keeps the stored URL.
    body.url = url;

    if f.no_secret_item {
        body.secret_item = None;
    } else if secret_item.is_some() {
        body.secret_item = secret_item;
    }

    if body.kind == Kind::Slack && body.secret_item.is_some() {
        return Err(CliError::usage(if f.secret_item.is_some() {
            "a slack channel is not signed (its URL is the secret): leave out --secret-item"
        } else {
            "a slack channel is not signed (its URL is the secret): pass --no-secret-item"
        }));
    }

    if body.kind == Kind::Email {
        if body.url.is_some() {
            return Err(CliError::usage("an email channel has no URL: leave out --url"));
        }

        if body.secret_item.is_some() {
            return Err(CliError::usage(if f.secret_item.is_some() {
                "an email channel is not signed: leave out --secret-item"
            } else {
                "an email channel is not signed: pass --no-secret-item"
            }));
        }

        body.email = Some(email_body(body.email.take(), &f.email, smtp_password)?);
    } else {
        if f.email.any() {
            return Err(CliError::usage("the SMTP flags (--smtp-host, --from, --to, …) are for --kind email only"));
        }

        if body.email.take().is_some() && body.url.is_none() {
            return Err(CliError::usage("an email channel becomes a webhook or slack channel only with a new --url"));
        }
    }

    Ok(body)
}

/// The resources a policy is limited to, as the API spells them.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scope {
    Servers {
        #[serde(default)]
        ids: Vec<String>,
    },
    Services {
        #[serde(default)]
        ids: Vec<String>,
    },
}

/// The body of `POST|PUT /notification-policies`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PolicyBody {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub min_severity: Severity,
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    pub events: Vec<Event>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_interval_secs: Option<u32>,
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_channel: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub email_users: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub email_roles: Vec<EmailRole>,
}

/// The ids `--email-channel` and `--email-user` resolved to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct People {
    pub channel: Option<String>,
    pub users: Vec<String>,
}

/// `--repeat`: seconds, a duration (`30m`, `4h`, `1d`, `1h30m`) or `never`
/// (`None`). The server accepts 300 to 604800 seconds.
pub fn parse_repeat(s: &str) -> Result<Option<u32>> {
    let t = s.trim();
    let bad = || {
        CliError::usage(format!(
            "--repeat {t}: use a duration from 5m to 7d (such as 30m, 4h or 1d), seconds (300 to 604800), or `never`"
        ))
    };

    let secs = if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        t.parse::<u64>().map_err(|_| bad())?
    } else {
        match parse_lifetime(t).map_err(|_| bad())? {
            None => return Ok(None),
            Some(minutes) => minutes.checked_mul(60).ok_or_else(bad)?,
        }
    };

    u32::try_from(secs).ok().filter(|s| REPEAT_SECS.contains(s)).map(Some).ok_or_else(bad)
}

pub(crate) fn dedup<T: PartialEq + Clone>(items: &[T]) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(items.len());

    for i in items {
        if !out.contains(i) {
            out.push(i.clone());
        }
    }

    out
}

/// Applies `--email-user`, `--email-role`, `--email-channel` and
/// `--no-email-recipients` (resolved to ids in `people`) to a policy body.
pub fn apply_people(body: &mut PolicyBody, f: &PolicyFlags, people: &People) -> Result<()> {
    if f.no_email_recipients {
        body.email_channel = None;
        body.email_users.clear();
        body.email_roles.clear();
    } else {
        if !f.email_users.is_empty() {
            body.email_users = dedup(&people.users);
        }

        if !f.email_roles.is_empty() {
            body.email_roles = dedup(&f.email_roles);
        }

        if let Some(c) = &people.channel {
            body.email_channel = Some(c.clone());
        }
    }

    let has_people = !body.email_users.is_empty() || !body.email_roles.is_empty();
    if has_people && body.email_channel.is_none() {
        return Err(CliError::usage(
            "--email-user and --email-role need --email-channel: the email channel (SMTP server) that sends",
        ));
    }

    if !has_people {
        body.email_channel = None;
    }

    if body.channels.is_empty() && !has_people {
        return Err(CliError::usage("a policy needs at least one --channel, --email-user or --email-role"));
    }

    Ok(())
}

/// The policy to send. `stored` is the policy being updated (`None`: a new
/// one); `channels` and `scope_ids` are the ids `--channel` and `--scope-id`
/// resolved to.
pub fn policy_body(
    stored: Option<PolicyBody>,
    f: &PolicyFlags,
    channels: &[String],
    scope_ids: &[String],
) -> Result<PolicyBody> {
    let repeat = f.repeat.as_deref().map(parse_repeat).transpose()?;

    let mut body = match stored {
        Some(b) => {
            if !f.any() {
                return Err(CliError::usage(NO_POLICY_CHANGE));
            }

            b
        }
        None => match (&f.name, f.min_severity) {
            (Some(name), Some(min_severity)) if !f.events.is_empty() && (!channels.is_empty() || f.people()) => {
                PolicyBody {
                    name: name.clone(),
                    enabled: true,
                    min_severity,
                    rules: Vec::new(),
                    scope: None,
                    events: Vec::new(),
                    repeat_interval_secs: None,
                    channels: Vec::new(),
                    email_channel: None,
                    email_users: Vec::new(),
                    email_roles: Vec::new(),
                }
            }
            _ => {
                return Err(CliError::usage(
                    "a new policy needs --name, --min-severity, at least one --event and at least one --channel (or --email-user or --email-role)",
                ));
            }
        },
    };

    if let Some(n) = &f.name {
        body.name.clone_from(n);
    }

    if let Some(s) = f.min_severity {
        body.min_severity = s;
    }

    if let Some(on) = switch(f.enabled, f.disabled) {
        body.enabled = on;
    }

    if !f.events.is_empty() {
        body.events = dedup(&f.events);
    }

    if !channels.is_empty() {
        body.channels = dedup(channels);
    }

    if f.all_rules {
        body.rules.clear();
    } else if !f.rules.is_empty() {
        body.rules = dedup(&f.rules);
    }

    match f.scope {
        None => {}
        Some(ScopeKind::Servers) => body.scope = Some(Scope::Servers { ids: dedup(scope_ids) }),
        Some(ScopeKind::Services) => body.scope = Some(Scope::Services { ids: dedup(scope_ids) }),
        Some(ScopeKind::All) if scope_ids.is_empty() => body.scope = None,
        Some(ScopeKind::All) => {
            return Err(CliError::usage("--scope all takes no --scope-id: it covers every resource"));
        }
    }

    if let Some(r) = repeat {
        body.repeat_interval_secs = r;
    }

    if body.repeat_interval_secs.is_some() && !body.events.contains(&Event::Fired) {
        return Err(CliError::usage(
            "reminders (--repeat) need --event fired: pass it, or turn reminders off with --repeat never",
        ));
    }

    Ok(body)
}

/// A stored channel or policy as the body an update starts from.
pub(crate) fn stored<T: serde::de::DeserializeOwned>(what: &str, v: &Value) -> Result<T> {
    T::deserialize(v).map_err(|e| {
        CliError::new(
            Exit::General,
            format!("the stored {what} has a value this CLI does not know ({e}); update the CLI"),
        )
        .with_code("unknown_value")
    })
}
