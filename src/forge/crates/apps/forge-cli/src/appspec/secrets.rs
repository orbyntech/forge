//! Plain and secret variables from flags, and reading secret values.

use std::path::PathBuf;

use crate::error::{CliError, Result};

/// Where a secret variable's value comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretSource {
    Stdin,
    File(PathBuf),
}

pub(super) fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && !k.starts_with(|c: char| c.is_ascii_digit())
        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `KEY=VALUE` pairs of `--env` (the value may be empty and may hold `=`).
pub fn parse_env(pairs: &[String]) -> Result<Vec<(String, String)>> {
    pairs
        .iter()
        .map(|p| match p.split_once('=') {
            Some((k, v)) if valid_key(k) => Ok((k.to_owned(), v.to_owned())),
            _ => Err(CliError::usage(format!("--env {p}: expected KEY=VALUE (letters, digits and `_` in KEY)"))),
        })
        .collect()
}

/// `KEY` or `KEY=@FILE` of `--secret-env`. `KEY=value` is refused: a value
/// on the command line ends up in the shell history and the process list.
pub fn parse_secret_env(specs: &[String]) -> Result<Vec<(String, SecretSource)>> {
    specs
        .iter()
        .map(|s| {
            let (key, source) = match s.split_once('=') {
                None => (s.as_str(), SecretSource::Stdin),
                Some((k, v)) => match v.strip_prefix('@').filter(|p| !p.is_empty() && *p != "-") {
                    Some(path) => (k, SecretSource::File(PathBuf::from(path))),
                    None if v == "@-" => (k, SecretSource::Stdin),
                    None => {
                        return Err(CliError::usage(format!(
                            "--secret-env {k}: a secret is never taken from the command line; pass `{k}` and pipe the value on stdin, or `{k}=@<file>`"
                        ))
                        .with_code("secret_on_command_line"));
                    }
                },
            };

            if valid_key(key) {
                Ok((key.to_owned(), source))
            } else {
                Err(CliError::usage(format!("--secret-env {s}: `{key}` is not a variable name")))
            }
        })
        .collect()
}

/// Trailing line breaks, including Windows' CR LF and a pipe's extra blank line.
pub(super) fn trim_newline(s: &str) -> &str {
    s.trim_end_matches(['\n', '\r'])
}

/// The value without a leading `KEY=`: `echo "KEY=value" | … --secret-env KEY`
/// means the value, not the line (warned, since it is a guess).
pub(super) fn strip_key_prefix<'a>(key: &str, value: &'a str) -> &'a str {
    let Some(rest) = value.strip_prefix(key).and_then(|r| r.strip_prefix('=')) else { return value };

    crate::errln!("warning: the value piped for secret `{key}` started with `{key}=`; that prefix was removed");

    rest
}

/// Resolves every secret's value. `stdin` is read at most once: one key
/// read from stdin takes all of it; several take one `KEY=VALUE` line each.
pub fn read_secrets(
    specs: &[(String, SecretSource)],
    stdin: impl FnOnce() -> Result<String>,
) -> Result<Vec<(String, String)>> {
    let from_stdin: Vec<&str> =
        specs.iter().filter(|(_, s)| *s == SecretSource::Stdin).map(|(k, _)| k.as_str()).collect();
    let piped = if from_stdin.is_empty() { String::new() } else { stdin()? };
    let mut out = Vec::new();

    for (key, source) in specs {
        let value = match source {
            SecretSource::File(path) => {
                let text =
                    std::fs::read_to_string(path).map_err(|e| CliError::usage(format!("{}: {e}", path.display())))?;
                trim_newline(&text).to_owned()
            }
            SecretSource::Stdin if from_stdin.len() == 1 => strip_key_prefix(key, trim_newline(&piped)).to_owned(),
            SecretSource::Stdin => piped
                .lines()
                .find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.to_owned()))
                .ok_or_else(|| CliError::usage(format!("stdin has no `{key}=<value>` line for --secret-env {key}")))?,
        };

        if value.is_empty() {
            return Err(CliError::usage(format!("the value of secret `{key}` is empty")));
        }

        if value.contains(['\n', '\r']) {
            return Err(CliError::usage(format!("the value of secret `{key}` may not contain line breaks")));
        }

        out.push((key.clone(), value));
    }

    Ok(out)
}
