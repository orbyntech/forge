//! Reading a channel URL or SMTP password from a file or stdin.

use std::path::PathBuf;

use crate::api::Api;
use crate::appspec::{SecretSource, read_secrets};
use crate::error::{CliError, Result};

use super::*;

/// A secret flag: `--url` (a channel URL) or `--smtp-password`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretFlag {
    Url,
    SmtpPassword,
}

impl SecretFlag {
    pub(crate) const fn flag(self) -> &'static str {
        match self {
            Self::Url => "--url",
            Self::SmtpPassword => "--smtp-password",
        }
    }

    pub(crate) const fn what(self) -> &'static str {
        match self {
            Self::Url => "a channel URL carries a token and",
            Self::SmtpPassword => "an SMTP password",
        }
    }
}

/// Where `--url` or `--smtp-password` reads its value from. A literal value
/// is refused without repeating it: it would stay in the shell history and
/// the process list.
pub fn secret_source(which: SecretFlag, spec: &str) -> Result<SecretSource> {
    match spec.strip_prefix('@') {
        Some("-") => Ok(SecretSource::Stdin),
        Some(path) if !path.is_empty() => Ok(SecretSource::File(PathBuf::from(path))),
        _ => {
            let (flag, what) = (which.flag(), which.what());
            Err(CliError::usage(format!(
                "{flag}: {what} is never taken from the command line; pass `{flag} @<file>`, or pipe it on stdin and pass `{flag} @-`"
            ))
            .with_code("secret_on_command_line"))
        }
    }
}

/// Where `--url` reads the URL from.
#[cfg(test)]
pub fn url_source(spec: &str) -> Result<SecretSource> {
    secret_source(SecretFlag::Url, spec)
}

/// The value `--url` or `--smtp-password` names. A URL loses surrounding
/// white space; a password keeps it (only the line break is dropped).
pub(crate) fn read_secret(which: SecretFlag, spec: &str, stdin: impl FnOnce() -> Result<String>) -> Result<String> {
    let source = secret_source(which, spec)?;
    read_secrets(&[(which.flag().trim_start_matches('-').to_owned(), source)], stdin)?
        .pop()
        .map(|(_, v)| if which == SecretFlag::Url { v.trim().to_owned() } else { v })
        .filter(|v| !v.is_empty())
        .ok_or_else(|| CliError::usage(format!("the value of {} is empty", which.flag())))
}

pub(crate) fn secret_from_flag(which: SecretFlag, spec: Option<&str>) -> Result<Option<String>> {
    use std::io::IsTerminal as _;
    spec.map(|s| {
        read_secret(which, s, || {
            if std::io::stdin().is_terminal() {
                return Err(CliError::usage(format!(
                    "pipe the value of {0} on stdin (it is never taken from a flag), or pass `{0} @<file>`",
                    which.flag()
                )));
            }

            Ok(std::io::read_to_string(std::io::stdin())?)
        })
    })
    .transpose()
}

/// Reads `--url` and `--smtp-password` (at most one of them from stdin) and
/// resolves `--secret-item`.
pub(crate) async fn resolve_flags(api: &mut Api, flags: &ChannelFlags) -> Result<Resolved> {
    if flags.url.as_deref() == Some("@-") && flags.email.smtp_password.as_deref() == Some("@-") {
        return Err(CliError::usage("only one of --url and --smtp-password can read stdin (`@-`)"));
    }

    Ok(Resolved {
        url: secret_from_flag(SecretFlag::Url, flags.url.as_deref())?,
        smtp_password: secret_from_flag(SecretFlag::SmtpPassword, flags.email.smtp_password.as_deref())?,
        secret_item: secret_item_id(api, flags.secret_item.as_deref()).await?,
    })
}
