//! `forge settings`: settings, the system email and the public address.

use clap::Subcommand;
use forge_api_types::server_setting::{PublicAddressRequest, SystemEmailTest, TimezoneRequest};
use forge_api_types::setting::SettingValue;
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::Result;
use crate::out::{self};
use crate::support::confirm;
use crate::{Global, Target, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum SettingsCmd {
    /// Workspace settings and instance facts.
    List,
    /// Set a setting.
    Set {
        key: String,
        value: String,
        #[arg(long)]
        yes: bool,
    },
    /// Reset a setting to its default.
    Unset {
        key: String,
        #[arg(long)]
        yes: bool,
    },
    /// Server settings: the public address and the effective forge.toml
    /// values (`system.update` on the platform).
    Server,
    /// The public address links use (alert emails, webhooks, approvals).
    #[command(subcommand)]
    PublicAddress(PublicAddressCmd),
    /// The time zone emails show times in, beside UTC.
    #[command(subcommand)]
    Timezone(TimezoneCmd),
    /// The SMTP server Forge sends account mail through (password reset
    /// links and notices).
    #[command(subcommand)]
    SystemEmail(SystemEmailCmd),
}

#[derive(Subcommand, Debug)]
pub enum SystemEmailCmd {
    /// Shows the SMTP settings (never the password).
    Get,
    /// Sets the SMTP server. Needs an MFA-verified session. With
    /// `--username`, pipe the password with `--password-stdin`; without it,
    /// the stored password is kept for the same server, port, TLS mode and
    /// user.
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
        /// Read the SMTP password from stdin.
        #[arg(long)]
        password_stdin: bool,
        /// Sender: `forge@example.com` or `Forge <forge@example.com>`.
        #[arg(long)]
        from: String,
        /// Put before every subject (`[forge]`).
        #[arg(long)]
        subject_prefix: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Clears the choice: Forge sends no account mail and the sign-in page
    /// hides "Forgot password?".
    Clear {
        #[arg(long)]
        yes: bool,
    },
    /// Sends a test message now and shows the SMTP result.
    Test {
        /// Recipient; default: your own email address.
        #[arg(long)]
        to: Option<String>,
    },
}

pub(crate) const SYSTEM_EMAIL_COLUMNS: &[(&str, &str)] = &[
    ("STATUS", "/status"),
    ("HOST", "/smtp_host"),
    ("PORT", "/smtp_port"),
    ("TLS", "/tls"),
    ("USER", "/username"),
    ("FROM", "/from"),
];

#[derive(Subcommand, Debug)]
pub enum PublicAddressCmd {
    /// Shows the address links use, the setting and the forge.toml fallback.
    Get,
    /// Sets it: an http(s) origin such as `https://forge.example.com` (no path).
    /// Needs an MFA-verified session.
    Set {
        url: String,
        #[arg(long)]
        yes: bool,
    },
    /// Clears the setting; links use `public_url` from forge.toml.
    Clear {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum TimezoneCmd {
    /// Shows the time zone and how an email writes a time.
    Get,
    /// Sets it: an IANA name such as `Europe/Amsterdam`. Needs an
    /// MFA-verified session.
    Set {
        name: String,
        #[arg(long)]
        yes: bool,
    },
    /// Back to UTC only.
    Clear {
        #[arg(long)]
        yes: bool,
    },
}

const TIMEZONE_COLUMNS: &[(&str, &str)] = &[("TIMEZONE", "/name"), ("EXAMPLE", "/example")];

pub(crate) const ADDRESS_COLUMNS: &[(&str, &str)] =
    &[("EFFECTIVE", "/effective"), ("SOURCE", "/source"), ("SETTING", "/setting"), ("CONFIGURED", "/configured")];

pub async fn settings(g: &Global, cmd: SettingsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        SettingsCmd::List => {
            let v = api.get("/api/v1/settings").await?;

            match g.output {
                out::Format::Table => show(g, &rows(&v, "/values"), Some(&[("KEY", "/key"), ("VALUE", "/value")])),
                _ => show(g, &v, None),
            }
        }
        SettingsCmd::Set { key, value, yes } => {
            confirm(g, yes, &format!("Set {key} = {value} on {}?", t.server))?;
            let v =
                api.call(Method::PUT, &format!("/api/v1/settings/{}", enc(&key)), Some(&setting_body(value)?)).await?;
            show(g, &v, None)
        }
        SettingsCmd::Unset { key, yes } => {
            confirm(g, yes, &format!("Reset {key} to its default on {}?", t.server))?;
            let v = api.call(Method::DELETE, &format!("/api/v1/settings/{}", enc(&key)), None).await?;
            show(g, &v, None)
        }
        SettingsCmd::Server => {
            let v = api.get("/api/v1/server/settings").await?;
            show(g, &v, None)
        }
        SettingsCmd::PublicAddress(PublicAddressCmd::Get) => {
            let v = api.get("/api/v1/server/settings").await?;
            show(g, &v["public_address"], Some(ADDRESS_COLUMNS))
        }
        SettingsCmd::PublicAddress(PublicAddressCmd::Set { url, yes }) => {
            confirm(g, yes, &format!("Set the public address of {} to {url}?", t.server))?;
            let v = api.call(Method::PUT, "/api/v1/server/public-address", Some(&public_address_body(url)?)).await?;
            show(g, &v, Some(ADDRESS_COLUMNS))
        }
        SettingsCmd::PublicAddress(PublicAddressCmd::Clear { yes }) => {
            confirm(g, yes, &format!("Clear the public address of {} (links use public_url)?", t.server))?;
            let v = api.call(Method::DELETE, "/api/v1/server/public-address", None).await?;
            show(g, &v, Some(ADDRESS_COLUMNS))
        }
        SettingsCmd::Timezone(cmd) => timezone(g, &t, &mut api, cmd).await,
        SettingsCmd::SystemEmail(cmd) => system_email(g, &t, &mut api, cmd).await,
    }
}

async fn timezone(g: &Global, t: &Target, api: &mut Api, cmd: TimezoneCmd) -> Result<()> {
    const PATH: &str = "/api/v1/server/timezone";

    let v = match cmd {
        TimezoneCmd::Get => api.get("/api/v1/server/settings").await?["timezone"].take(),
        TimezoneCmd::Set { name, yes } => {
            confirm(g, yes, &format!("Show times in emails from {} in {name}?", t.server))?;
            api.call(Method::PUT, PATH, Some(&timezone_body(name)?)).await?
        }
        TimezoneCmd::Clear { yes } => {
            confirm(g, yes, &format!("Show times in emails from {} in UTC only?", t.server))?;
            api.call(Method::DELETE, PATH, None).await?
        }
    };

    show(g, &v, Some(TIMEZONE_COLUMNS))
}

pub(crate) async fn system_email(g: &Global, t: &Target, api: &mut Api, cmd: SystemEmailCmd) -> Result<()> {
    match cmd {
        SystemEmailCmd::Get => {
            let v = api.get("/api/v1/server/settings").await?;
            show(g, &v["system_email"], Some(SYSTEM_EMAIL_COLUMNS))
        }
        SystemEmailCmd::Set { host, port, tls, username, password_stdin, from, subject_prefix, yes } => {
            let password = if password_stdin { Some(secret_from_stdin("SMTP password")?) } else { None };
            confirm(g, yes, &format!("Send account mail of {} through {host}?", t.server))?;
            let body = json!({
                "smtp_host": host,
                "smtp_port": port,
                "tls": tls,
                "username": username,
                "password": password,
                "from": from,
                "subject_prefix": subject_prefix,
            });
            let v = api.call(Method::PUT, "/api/v1/server/system-email", Some(&body)).await?;
            show(g, &v, Some(SYSTEM_EMAIL_COLUMNS))
        }
        SystemEmailCmd::Clear { yes } => {
            confirm(g, yes, &format!("Stop account mail on {} (no password reset by email)?", t.server))?;
            let v = api.call(Method::DELETE, "/api/v1/server/system-email", None).await?;
            show(g, &v, Some(SYSTEM_EMAIL_COLUMNS))
        }
        SystemEmailCmd::Test { to } => {
            let v = api.post("/api/v1/server/system-email/test", &email_test_body(to)?).await?;
            show(g, &v, Some(&[("SENT", "/sent"), ("TO", "/to"), ("SMTP", "/smtp_reply"), ("ERROR", "/error")]))
        }
    }
}

/// The body of `PUT /api/v1/settings/{key}`.
pub(super) fn setting_body(value: String) -> Result<Value> {
    Ok(serde_json::to_value(SettingValue { value })?)
}

/// The body of `PUT /api/v1/server/public-address`.
pub(super) fn public_address_body(url: String) -> Result<Value> {
    Ok(serde_json::to_value(PublicAddressRequest { value: url })?)
}

/// The body of `PUT /api/v1/server/timezone`.
pub(super) fn timezone_body(name: String) -> Result<Value> {
    Ok(serde_json::to_value(TimezoneRequest { name })?)
}

/// The body of `POST /api/v1/server/system-email/test`.
pub(super) fn email_test_body(to: Option<String>) -> Result<Value> {
    Ok(serde_json::to_value(SystemEmailTest { to })?)
}

#[cfg(test)]
mod tests;
