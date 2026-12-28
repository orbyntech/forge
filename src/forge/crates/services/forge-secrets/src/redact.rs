//! Masks secrets in a command line.
//!
//! It works on what secrets look like and on the names people give them, so
//! it catches the usual ways to pass one, not every way. That is why the
//! commands need `remote.history`. The nodes mask what runs in a terminal and
//! the server what somebody sends as one command.

use std::sync::LazyLock;

use regex::Regex;

/// Stands in for what was removed.
pub const MASK: &str = "***";

/// Part of a flag's, variable's or field's name that says its value is secret.
const NAMES: &str = r"(?:passw(?:or)?d|passwd|pwd|passphrase|secret|token|api[-_]?key|access[-_]?key|private[-_]?key|account[-_]?key|credentials?|auth)";

/// One pattern; `${keep}` stays and the rest of the match is masked.
struct Rule(Regex);

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let patterns = [
        // --password=x, API_TOKEN=x, "secret": "x", password: x
        format!(r#"(?i)(?P<keep>[\w.-]*{NAMES}[\w.-]*["']?\s*[=:]\s*(?:(?:bearer|basic|token)\s+)?)(?:'[^']*'|"[^"]*"|[^\s'"&;,}}]+)"#),
        // --password x
        format!(r#"(?i)(?P<keep>(?:^|\s)--?[\w-]*{NAMES}[\w-]*\s+)(?:'[^']*'|"[^"]*"|[^\s-][^\s]*)"#),
        // scheme://user:password@host
        r"(?P<keep>[a-zA-Z][\w+.-]*://[^\s/:@]*:)[^\s/@]+(?:@)".to_owned(),
        // Authorization headers
        r"(?i)(?P<keep>\b(?:bearer|basic)\s+)[\w.~+/=-]{8,}".to_owned(),
        // Well-known key formats
        r"(?P<keep>)\b(?:gh[pousr]_\w{20,}|github_pat_\w{20,}|glpat-[\w-]{16,}|xox[abprs]-[\w-]{10,}|AKIA[0-9A-Z]{16}|sk-[\w-]{20,}|fk_\w+)".to_owned(),
        r"(?P<keep>)\beyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]*".to_owned(),
        // Short flags in a line: `mysql -psecret`, `sshpass -p secret`, `curl -u ann:secret`
        r"(?P<keep>\b(?:mysql(?:dump|admin)?|mariadb(?:-dump|-admin)?)\b[^|;&]*?\s-p)[^\s|;&]+".to_owned(),
        r"(?P<keep>\b(?:redis-cli\b[^|;&]*?\s-a|(?:sshpass|mongosh|mongo|mongodump|mongorestore|rabbitmqadmin|(?:docker|podman)\s+login)\b[^|;&]*?\s-p|(?:sqlcmd|bcp)\b[^|;&]*?\s-P|ldap(?:search|modify|add)\b[^|;&]*?\s-w)\s*)[^\s|;&]+".to_owned(),
        r"(?P<keep>\bcurl\b[^|;&]*?\s-u\s*[^\s:|;&]+:)[^\s|;&]+".to_owned(),
    ];

    // The patterns are constants; the tests compile every one.
    patterns.iter().filter_map(|p| Regex::new(p).ok()).map(Rule).collect()
});

/// A flag whose next argument is a secret.
static FLAG: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(&format!(r"(?i)^--?[\w-]*{NAMES}[\w-]*$")).ok());

/// Builds the patterns, which takes longer than a short command runs.
pub fn prepare() {
    LazyLock::force(&RULES);
    LazyLock::force(&FLAG);
}

/// Programs whose short flag takes a password: the flag, and whether the
/// value may only be attached (`mysql -psecret`; `-p` alone asks for it).
const SHORT_FLAGS: &[(&[&str], &str, bool)] = &[
    (&["mysql", "mysqldump", "mysqladmin", "mariadb", "mariadb-dump", "mariadb-admin"], "-p", true),
    (&["redis-cli"], "-a", false),
    (&["sshpass", "mongosh", "mongo", "mongodump", "mongorestore", "docker", "podman"], "-p", false),
    (&["sqlcmd", "bcp"], "-P", false),
    (&["curl"], "-u", false),
    (&["rabbitmqadmin"], "-p", false),
    (&["ldapsearch", "ldapmodify", "ldapadd"], "-w", false),
];

/// Masks the argument after a flag with a secret's name (`--password x`).
fn long_flags(args: &mut [String]) {
    for i in 1..args.len() {
        let is_flag = FLAG.as_ref().is_some_and(|f| f.is_match(&args[i - 1]));
        if is_flag && !args[i].starts_with('-') {
            args[i] = MASK.to_owned();
        }
    }
}

/// The arguments with passwords in short flags masked.
fn short_flags(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = args.to_vec();
    let name = |a: &str| a.rsplit('/').next().unwrap_or(a).to_owned();
    let rule = args.iter().take(6).enumerate().find_map(|(i, a)| {
        let program = name(a);

        SHORT_FLAGS.iter().find(|(p, ..)| p.contains(&program.as_str())).map(|r| (i, program, r))
    });

    let Some((at, program, (_, flag, attached_only))) = rule else { return out };

    // `docker run -p 80:80` publishes a port: only `login` takes a password.
    if matches!(program.as_str(), "docker" | "podman") && !args.iter().any(|a| a == "login") {
        return out;
    }

    let mut value_next = false;

    for a in out.iter_mut().skip(at + 1) {
        if std::mem::take(&mut value_next) {
            *a = mask_value(&program, a);
        } else if a == flag {
            value_next = !attached_only;
        } else if a.len() > flag.len() && a.starts_with(flag) && !a.starts_with("--") {
            *a = format!("{flag}{MASK}");
        }
    }

    out
}

/// `curl -u name:password` keeps the name.
fn mask_value(program: &str, value: &str) -> String {
    match value.split_once(':').filter(|_| program == "curl") {
        Some((user, _)) => format!("{user}:{MASK}"),
        None => MASK.to_owned(),
    }
}

/// An argument as somebody would type it.
fn quoted(a: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "_-./:=@%+,~*?[]{}^".contains(c);

    if !a.is_empty() && a.chars().all(plain) { a.to_owned() } else { format!("'{}'", a.replace('\'', "'\\''")) }
}

/// The program's arguments as one line, without control characters and with
/// secrets masked.
#[must_use]
pub fn command_line(args: &[String]) -> String {
    let mut args = short_flags(args);
    long_flags(&mut args);

    // Each argument first: quoting would hide where a value ends.
    text(&args.iter().map(|a| quoted(&text(a))).collect::<Vec<_>>().join(" "))
}

/// Text that is a command already (`sh -c "…"`), cleaned the same way.
#[must_use]
pub fn text(command: &str) -> String {
    let mut line: String = command.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();

    for Rule(r) in RULES.iter() {
        line = r
            .replace_all(&line, |c: &regex::Captures<'_>| {
                let keep = c.name("keep").map_or("", |k| k.as_str());
                let at = if c[0].ends_with('@') && keep.contains("://") { "@" } else { "" };

                format!("{keep}{MASK}{at}")
            })
            .into_owned();
    }

    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(args: &[&str]) -> String {
        command_line(&args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn every_pattern_compiles() {
        prepare();
        assert!(FLAG.is_some());
        assert_eq!(RULES.len(), 9);
    }

    #[test]
    fn secrets_are_masked_however_they_are_passed() {
        for (args, want) in [
            (&["mysql", "-uroot", "-phunter2", "shop"][..], "mysql -uroot -p*** shop"),
            (&["sudo", "mysqldump", "-phunter2"], "sudo mysqldump -p***"),
            (&["redis-cli", "-a", "hunter2", "ping"], "redis-cli -a '***' ping"),
            (&["curl", "-u", "ann:hunter2", "https://x"], "curl -u ann:*** https://x"),
            (&["docker", "login", "-u", "ann", "-p", "hunter2"], "docker login -u ann -p '***'"),
            (&["env", "DB_PASSWORD=hunter2", "./run"], "env DB_PASSWORD=*** ./run"),
            (&["tool", "--api-key", "hunter2", "go"], "tool --api-key *** go"),
            (&["tool", "--token=hunter2"], "tool --token=***"),
            (&["psql", "postgres://shop:hunter2@db/shop"], "psql postgres://shop:***@db/shop"),
        ] {
            let got = line(args).replace("'***'", "***");
            assert_eq!(got, want.replace("'***'", "***"));
        }

        for args in [
            &["curl", "-H", "Authorization: Bearer hunter2hunter2"][..],
            &["curl", "-d", r#"{"password": "hunter2"}"#],
            &["sh", "-c", "export TOKEN='hunter2 x'; run"],
            &["git", "clone", "https://ghp_hunter2hunter2hunter2hunter2@example.com/a"],
            &["sqlcmd", "-S", "db", "-P", "hunter2"],
            &["tool", "--password", "it's hunter2"],
            &["tool", "-password", "a hunter2"],
        ] {
            assert!(!line(args).contains("hunter2"), "{}", line(args));
        }
    }

    #[test]
    fn short_flags_in_a_line_are_masked() {
        for line in [
            "mysql -uroot -phunter2 shop | wc -l",
            "sudo mysqldump -phunter2 shop",
            "cd /srv && redis-cli -a hunter2 ping",
            "sshpass -p hunter2 ssh x",
            "sshpass -phunter2 ssh x",
            "echo a; docker login -u ann -p hunter2 example.com",
            "curl -s -u ann:hunter2 https://example.com",
            "sqlcmd -S db -P hunter2",
        ] {
            let got = text(line);
            assert!(!got.contains("hunter2") && got.contains(MASK), "{got}");
        }

        for line in ["docker run -p 80:80 nginx", "mysql -p shop", "cp -p a b; mysql shop", "mysql -P 3306 shop"] {
            assert_eq!(text(line), line);
        }
    }

    #[test]
    fn ordinary_commands_stay_as_they_are() {
        for (args, want) in [
            (&["rm", "-rf", "/srv/shop"][..], "rm -rf /srv/shop"),
            (&["docker", "run", "-p", "80:80", "nginx"], "docker run -p 80:80 nginx"),
            (&["cp", "-p", "a", "b"], "cp -p a b"),
            (&["mysql", "-p", "shop"], "mysql -p shop"),
            (&["passwd", "ann"], "passwd ann"),
            (&["echo", "a b", ""], "echo 'a b' ''"),
            (&["printf", "a\nb\u{1b}[2J"], "printf 'a b [2J'"),
        ] {
            assert_eq!(line(args), want);
        }
    }
}
