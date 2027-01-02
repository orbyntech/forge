//! Checking custom Nginx configuration.

use super::*;

/// Statements of a free nginx block, read the way nginx's own parser
/// (`ngx_conf_read_token`) splits words, so quoting, escapes and comments
/// cannot hide a directive. Errors on input nginx itself would refuse.
pub(crate) fn statements(text: &str) -> Result<Vec<Stmt>, CustomError> {
    fn unescape(raw: &[char]) -> String {
        let mut out = String::new();
        let mut i = 0;

        while i < raw.len() {
            if raw[i] == '\\' && i + 1 < raw.len() {
                let mapped = match raw[i + 1] {
                    c @ ('"' | '\'' | '\\') => Some(c),
                    't' => Some('\t'),
                    'r' => Some('\r'),
                    'n' => Some('\n'),
                    _ => None,
                };

                if let Some(c) = mapped {
                    out.push(c);
                    i += 2;

                    continue;
                }
            }

            out.push(raw[i]);
            i += 1;
        }

        out
    }

    let chars: Vec<char> = text.chars().collect();
    let mut line_of = Vec::with_capacity(chars.len());
    let mut line = 1usize;

    for &c in &chars {
        line_of.push(line);

        if c == '\n' {
            line += 1;
        }
    }

    let at = |pos: usize| line_of.get(pos).copied().unwrap_or(line);
    let mut stmts: Vec<Stmt> = Vec::new();
    let mut words = 0usize; // words of the current statement

    // Open blocks (their directive names); `cur` names the current statement.
    let mut stack: Vec<String> = Vec::new();
    let mut cur = String::new();
    let (mut last_space, mut need_space, mut sharp, mut quoted) = (true, false, false, false);
    let (mut d_quoted, mut s_quoted, mut variable) = (false, false, false);
    let mut start = 0usize;

    for (pos, &ch) in chars.iter().enumerate() {
        if ch == '\n' && sharp {
            sharp = false;
        }

        if sharp {
            continue;
        }

        if quoted {
            quoted = false;
            continue;
        }

        let space = matches!(ch, ' ' | '\t' | '\r' | '\n');

        if need_space {
            if space {
                last_space = true;
                need_space = false;

                continue;
            }

            match ch {
                ';' => {
                    words = 0;
                    last_space = true;
                    need_space = false;

                    continue;
                }
                '{' => {
                    words = 0;
                    stack.push(std::mem::take(&mut cur));
                    last_space = true;
                    need_space = false;

                    continue;
                }
                ')' => {
                    last_space = true;
                    need_space = false;
                }
                _ => return Err(CustomError::at(at(pos), format!("unexpected `{ch}`"))),
            }
        }

        if last_space {
            start = pos;

            if space {
                continue;
            }

            match ch {
                ';' | '{' => {
                    if words == 0 {
                        return Err(CustomError::at(at(pos), format!("unexpected `{ch}`")));
                    }

                    words = 0;

                    if ch == '{' {
                        stack.push(std::mem::take(&mut cur));
                    }

                    continue;
                }
                '}' => {
                    if words != 0 {
                        return Err(CustomError::at(at(pos), "unexpected `}` (missing `;`?)"));
                    }

                    if stack.pop().is_none() {
                        return Err(CustomError::at(at(pos), "unbalanced `}`"));
                    }

                    continue;
                }
                '#' => {
                    sharp = true;
                    continue;
                }
                '\\' => {
                    quoted = true;
                    last_space = false;

                    continue;
                }
                '"' => {
                    start = pos + 1;
                    d_quoted = true;
                    last_space = false;

                    continue;
                }
                '\'' => {
                    start = pos + 1;
                    s_quoted = true;
                    last_space = false;

                    continue;
                }
                '$' => {
                    variable = true;
                    last_space = false;

                    continue;
                }
                _ => {
                    last_space = false;
                    continue;
                }
            }
        }

        // Inside a word.
        if ch == '{' && variable {
            continue;
        }

        variable = false;

        if ch == '\\' {
            quoted = true;
            continue;
        }

        if ch == '$' {
            variable = true;
            continue;
        }

        let mut found = false;

        if d_quoted {
            if ch == '"' {
                d_quoted = false;
                need_space = true;
                found = true;
            }
        } else if s_quoted {
            if ch == '\'' {
                s_quoted = false;
                need_space = true;
                found = true;
            }
        } else if space || ch == ';' || ch == '{' {
            last_space = true;
            found = true;
        }

        if found {
            let word = unescape(&chars[start..pos]);

            if words == 0 {
                stmts.push(Stmt { words: vec![word.clone()], parent: stack.last().cloned(), line: at(start) });
                cur = word;
            } else if let Some(s) = stmts.last_mut() {
                s.words.push(word);
            }

            words += 1;

            if ch == ';' {
                words = 0;
            } else if ch == '{' {
                words = 0;
                stack.push(std::mem::take(&mut cur));
            }
        }
    }

    if !last_space || need_space || words != 0 || d_quoted || s_quoted {
        return Err(CustomError::at(line, "the file ends in the middle of a directive (missing `;`?)"));
    }

    if !stack.is_empty() {
        return Err(CustomError::at(line, "unbalanced `{`"));
    }

    Ok(stmts)
}

/// The names of the directives directly inside a custom configuration.
pub(crate) fn custom_directives(text: &str) -> std::collections::BTreeSet<String> {
    // What Nginx would refuse was refused before it got here.
    statements(text)
        .into_iter()
        .flatten()
        .filter(|s| s.parent.is_none())
        .filter_map(|s| s.words.into_iter().next())
        .collect()
}

/// Checks a free nginx block (the profile's global block, at `http {}`
/// level) against [`ALLOWED`], and refuses Unix sockets (a local socket such
/// as Docker's is root on the node). `nginx -t` still checks the syntax;
/// saving or applying a non-empty block also needs `server.command` (MFA).
pub fn check_custom_block(text: &str) -> Result<(), CustomError> {
    check_custom(text, None)
}

/// [`check_custom_block`] for an endpoint's custom configuration: also allows
/// the endpoint's own managed files (its `htpasswd` and log files).
pub(crate) fn check_custom(text: &str, site: Option<&SiteSpec>) -> Result<(), CustomError> {
    if text.len() > 64 * 1024 || text.contains('\0') {
        return Err(CustomError::at(1, "the custom configuration is too large (64 KiB at most)"));
    }

    if let Some(i) = text.to_ascii_lowercase().find("unix:") {
        let line = text[..i].matches('\n').count() + 1;
        return Err(CustomError::at(line, "Unix sockets are not allowed"));
    }

    for s in statements(text)? {
        let name = s.words.first().cloned().unwrap_or_default();

        let ok = if s.parent.as_deref().is_some_and(|p| DATA_BLOCKS.contains(&p)) {
            name != "include"
        } else {
            ALLOWED.contains(&name.as_str())
                || ALLOWED_EXTRA.contains(&name.as_str())
                || site.is_some_and(|spec| spec.managed_file_ok(&s.words))
        };

        if !ok {
            return Err(CustomError {
                line: s.line,
                message: format!("`{name}` is not allowed here (see the list of supported directives)"),
                directive: Some(name),
            });
        }
    }

    Ok(())
}
