//! Redaction applied before a history entry is written: secret flag and
//! argument values in argv, and secrets in captured output (Forge one-time
//! tokens, bearer tokens, JWTs and secret-named JSON, YAML, XML and
//! `KEY=value` fields).

/// What a redacted value is replaced with.
pub const MASK: &str = "•••";

/// Prefixes of Forge's one-time tokens: API keys, log ingest keys, webhook URLs.
const TOKEN_PREFIXES: [&str; 3] = ["fk_", "flk_", "whk_"];

/// Name segments that mark a secret.
const SECRET_WORDS: [&str; 11] =
    ["secret", "secrets", "token", "tokens", "password", "passwd", "passphrase", "key", "apikey", "credential", "pat"];

/// Final segments that describe a secret rather than hold it (`key_id`, `token_hint`).
const NOT_SECRET_TAILS: [&str; 18] = [
    "id",
    "ids",
    "name",
    "names",
    "fingerprint",
    "prefix",
    "hint",
    "count",
    "file",
    "path",
    "at",
    "ms",
    "kind",
    "type",
    "url",
    "expires",
    "days",
    "set",
];

/// Whether a flag, argument or field name holds a secret (`--secret-env`,
/// `client_secret`, `apiKey`, `FORGE_TOKEN`), but not one that only names
/// or describes one (`key_id`, `token_prefix`).
#[must_use]
pub fn is_secret_name(name: &str) -> bool {
    let words = words(name);
    let secret = words.iter().any(|w| SECRET_WORDS.contains(&w.as_str()));
    let describes = words.len() > 1 && words.last().is_some_and(|w| NOT_SECRET_TAILS.contains(&w.as_str()));

    secret && !describes
}

/// Splits `clientSecret`, `client_secret`, `--secret-env` into lower-case words.
fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;

    for c in name.chars() {
        if !c.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }

            prev_lower = false;

            continue;
        }

        if c.is_ascii_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }

        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        cur.push(c.to_ascii_lowercase());
    }

    if !cur.is_empty() {
        out.push(cur);
    }

    out
}

/// Masks a value, keeping the name of a `NAME=value` pair (`--secret-env`).
fn mask_value(v: &str) -> String {
    match v.split_once('=') {
        Some((name, _)) if !name.is_empty() && !name.contains(char::is_whitespace) => format!("{name}={MASK}"),
        _ => MASK.to_owned(),
    }
}

// ------------------------------------------------------------------ argv

/// Redacts argv using the command definitions: values of secret-named
/// flags (`--token x`, `--password=x`, `-p x`) and secret-named positional
/// arguments. Unknown flags with a secret name lose the value that follows.
#[must_use]
pub fn argv(root: &clap::Command, argv: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(argv.len());
    let mut chain: Vec<&clap::Command> = vec![root];
    let mut positional = 0usize;
    let mut mask_next = false;
    let mut literal = false;

    for (i, tok) in argv.iter().enumerate() {
        if i == 0 {
            out.push(tok.clone());
            continue;
        }

        if mask_next {
            out.push(mask_value(tok));
            mask_next = false;

            continue;
        }

        if !literal && tok == "--" {
            literal = true;
            out.push(tok.clone());

            continue;
        }

        if !literal && let Some(flag) = tok.strip_prefix("--").filter(|f| !f.is_empty()) {
            let (name, value) = match flag.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (flag, None),
            };

            let arg = chain.iter().rev().find_map(|c| c.get_arguments().find(|a| a.get_long() == Some(name)));
            let secret = is_secret_name(name) || arg.is_some_and(|a| is_secret_name(a.get_id().as_str()));
            let takes = arg.is_none_or(|a| a.get_action().takes_values());

            match value {
                Some(v) if secret => out.push(format!("--{name}={}", mask_value(v))),
                _ => out.push(tok.clone()),
            }

            mask_next = secret && takes && value.is_none();

            continue;
        }

        if !literal && tok.len() > 1 && tok.starts_with('-') && !tok[1..].starts_with(|c: char| c.is_ascii_digit()) {
            let short = tok[1..].chars().next();
            let arg = chain
                .iter()
                .rev()
                .find_map(|c| c.get_arguments().find(|a| a.get_short().is_some() && a.get_short() == short));
            let secret = arg.is_some_and(|a| is_secret_name(a.get_id().as_str()) && a.get_action().takes_values());

            match secret {
                true if tok.len() > 2 => out.push(format!("{}{MASK}", &tok[..2])),
                _ => out.push(tok.clone()),
            }

            mask_next = secret && tok.len() == 2;

            continue;
        }

        let current = chain.last().copied().unwrap_or(root);

        if !literal && let Some(sub) = current.find_subcommand(tok) {
            chain.push(sub);
            positional = 0;
            out.push(tok.clone());

            continue;
        }

        let arg = current.get_positionals().nth(positional);

        // A repeatable positional keeps taking the following values.
        if !arg.is_some_and(|a| matches!(a.get_action(), clap::ArgAction::Append)) {
            positional += 1;
        }

        let secret = arg.is_some_and(|a| is_secret_name(a.get_id().as_str()));
        out.push(if secret { mask_value(tok) } else { tok.clone() });
    }

    out
}

// ------------------------------------------------------------------ output

/// Redacts secrets in captured output.
#[must_use]
pub fn text(s: &str) -> String {
    let fields = json_fields(s);
    let mut lines = fields.lines().map(line).collect::<Vec<_>>().join("\n");

    // `lines()` drops the final newline; keep the text's shape.
    if fields.ends_with('\n') {
        lines.push('\n');
    }

    tokens(&lines)
}

/// `"name": "value"` with a secret name → `"name": "•••"`.
fn json_fields(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut last = 0usize;
    let mut i = 0usize;

    while i < b.len() {
        if b[i] != b'"' {
            i += 1;
            continue;
        }

        let Some(key_end) = string_end(b, i) else { break };
        let key = &s[i + 1..key_end];
        let mut j = key_end + 1;

        while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
            j += 1;
        }

        if j >= b.len() || b[j] != b':' {
            i = key_end + 1;
            continue;
        }

        j += 1;

        while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
            j += 1;
        }

        if j < b.len() && b[j] == b'"' && is_secret_name(key) {
            let Some(val_end) = string_end(b, j) else { break };
            out.push_str(&s[last..=j]);
            out.push_str(MASK);
            last = val_end;
            i = val_end + 1;

            continue;
        }

        i = key_end + 1;
    }

    out.push_str(&s[last..]);

    out
}

/// Index of the closing quote of the JSON string opening at `start`.
fn string_end(b: &[u8], start: usize) -> Option<usize> {
    let mut k = start + 1;

    while k < b.len() {
        match b[k] {
            b'\\' => k += 2,
            b'"' => return Some(k),
            b'\n' => return None,
            _ => k += 1,
        }
    }

    None
}

/// One line of human, YAML, XML or `KEY=value` output.
fn line(l: &str) -> String {
    let indent = l.len() - l.trim_start().len();
    let body = &l[indent..];
    let item = body.strip_prefix("- ").map_or(0, |_| 2);
    let rest = &body[item..];

    // `token: value` (key/value output and YAML).
    if let Some((key, value)) = rest.split_once(':')
        && !key.is_empty()
        && !key.contains(char::is_whitespace)
        && !key.contains('"')
        && value.starts_with(' ')
        && !value.trim().is_empty()
        && is_secret_name(key)
    {
        return format!("{}{key}: {MASK}", &l[..indent + item]);
    }

    // `<token>value</token>` (XML output).
    if let Some(open) = rest.strip_prefix('<')
        && let Some((tag, tail)) = open.split_once('>')
        && tail.ends_with(&format!("</{tag}>"))
        && is_secret_name(tag)
        && tail.len() > tag.len() + 3
    {
        return format!("{}<{tag}>{MASK}</{tag}>", &l[..indent + item]);
    }

    env_pairs(l)
}

/// `FORGE_TOKEN=value` and `export API_KEY=value` → value masked.
fn env_pairs(l: &str) -> String {
    l.split(' ')
        .map(|w| match w.split_once('=') {
            Some((k, v))
                if !v.is_empty()
                    && !k.is_empty()
                    && k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
                    && is_secret_name(k) =>
            {
                format!("{k}={MASK}")
            }
            _ => w.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '~' || c == '+' || c == '/' || c == '='
}

/// Forge one-time tokens, `Bearer …` and JWTs anywhere in the text.
fn tokens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;

    while !rest.is_empty() {
        let at_boundary = out.chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');

        if at_boundary && let Some(len) = secret_at(rest) {
            let (keep, masked) = len;
            out.push_str(&rest[..keep]);
            out.push_str(MASK);
            rest = &rest[keep + masked..];

            continue;
        }

        let Some(c) = rest.chars().next() else { break };
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }

    out
}

/// `(bytes kept, bytes masked)` when a secret starts at the front of `s`.
fn secret_at(s: &str) -> Option<(usize, usize)> {
    let run = |from: usize| s[from..].find(|c: char| !is_token_char(c)).unwrap_or(s.len() - from);

    for p in TOKEN_PREFIXES {
        if s.starts_with(p) {
            let n = run(p.len());

            if n >= 8 {
                return Some((p.len(), n));
            }
        }
    }

    for p in ["Bearer ", "bearer "] {
        if s.starts_with(p) {
            let n = run(p.len());

            if n >= 8 {
                return Some((p.len(), n));
            }
        }
    }

    if s.starts_with("eyJ") {
        let n = run(0);

        if n >= 20 && s[..n].matches('.').count() >= 2 {
            return Some((0, n));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use clap::{Arg, ArgAction, Command};

    use super::*;

    fn root() -> Command {
        Command::new("forge")
            .arg(Arg::new("token").long("token").global(true))
            .arg(Arg::new("output").long("output").short('o').global(true))
            .subcommand(
                Command::new("services").subcommand(
                    Command::new("create")
                        .arg(Arg::new("name"))
                        .arg(Arg::new("secret_env").long("secret-env").action(ArgAction::Append))
                        .arg(Arg::new("password").long("db-pass").short('p'))
                        .arg(Arg::new("show_token").long("show-token").action(ArgAction::SetTrue))
                        .arg(Arg::new("image").long("image")),
                ),
            )
            .subcommand(
                Command::new("vault").subcommand(Command::new("set").arg(Arg::new("name")).arg(Arg::new("secret"))),
            )
    }

    fn redact(args: &str) -> String {
        let v: Vec<String> = args.split(' ').map(str::to_owned).collect();

        argv(&root(), &v).join(" ")
    }

    #[test]
    fn names() {
        for n in ["--secret-env", "client_secret", "apiKey", "FORGE_TOKEN", "password", "db-passphrase", "key"] {
            assert!(is_secret_name(n), "{n}");
        }

        for n in ["key_id", "token_prefix", "keyboard", "name", "image", "public_key_fingerprint", "monkey"] {
            assert!(!is_secret_name(n), "{n}");
        }
    }

    #[test]
    fn argv_flags_and_positionals() {
        assert_eq!(
            redact("forge --token abc services create web --secret-env DB_PASS=hunter2 --image nginx"),
            "forge --token ••• services create web --secret-env DB_PASS=••• --image nginx"
        );
        assert_eq!(
            redact("forge services create web --token=abc -p s3cret"),
            "forge services create web --token=••• -p •••"
        );
        assert_eq!(redact("forge services create web -ps3cret"), "forge services create web -p•••");
        assert_eq!(redact("forge services create web --show-token x"), "forge services create web --show-token x");
        assert_eq!(redact("forge vault set db hunter2"), "forge vault set db •••");
        assert_eq!(redact("forge services create web --api-key zzz"), "forge services create web --api-key •••");
    }

    #[test]
    fn output_json_yaml_xml_env() {
        let json = r#"{"id":"k1","token":"flk_abcdefghijk","nested":{"client_secret": "s3cr\"et"},"key_id":"kid"}"#;
        let r = text(json);
        assert!(!r.contains("abcdefghijk") && !r.contains("s3cr"), "{r}");
        assert!(r.contains(r#""key_id":"kid""#), "{r}");

        let human = "name:   ci\ntoken:  plain-secret-value\n  - password: pw1\n<secret>xyz</secret>\nexport FORGE_TOKEN=abc123 other=1";
        let r = text(human);
        assert!(
            !r.contains("plain-secret-value") && !r.contains("pw1") && !r.contains("xyz") && !r.contains("abc123"),
            "{r}"
        );
        assert!(r.contains("name:   ci") && r.contains("other=1"), "{r}");
    }

    #[test]
    fn output_tokens_anywhere() {
        let s = "key fk_ab12cd_0123456789abcdef issued; header Authorization: Bearer abc.def-ghi_jkl\nurl https://h/hooks/whk_ZZZZZZZZZZZZ ok jwt eyJhbGciOi.eyJzdWIiOiJ4In0.sig ok";
        let r = text(s);

        for leak in ["0123456789abcdef", "abc.def-ghi_jkl", "ZZZZZZZZZZZZ", "eyJzdWIi"] {
            assert!(!r.contains(leak), "{leak} in {r}");
        }

        assert!(r.contains("fk_•••") && r.contains("Bearer •••") && r.contains("whk_•••"), "{r}");
        assert_eq!(text("flk_short"), "flk_short");
    }
}
