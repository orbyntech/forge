//! Accounts that can log in over SSH without Forge (D-338): with a key in
//! `authorized_keys`, or with a password.
//!
//! The agent's facts name them (`direct_logins`), so that people see the
//! ways into a node that login grants and command rules do not cover.
//! Nothing is changed, and no key or hash leaves the node: only how many
//! keys there are and whether a password works. Only the helper (root) can
//! tell.

use std::path::PathBuf;

use forge_core::login_grants::DirectLogin;

/// The most bytes read of one `authorized_keys` file.
#[cfg(unix)]
const LARGEST: u64 = 1 << 20;

/// The parts of `sshd -T` that matter here.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sshd {
    keys: bool,
    password: bool,
    /// `yes`, `no`, `prohibit-password`, `forced-commands-only`.
    root: String,
    key_files: Vec<String>,
}

impl Sshd {
    /// Reads `sshd -T`. What it leaves out has the default of OpenSSH.
    fn parse(text: &str) -> Self {
        let of = |key: &str| {
            text.lines().find_map(|l| l.split_once(' ').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v))
        };

        let on = |key: &str| of(key).unwrap_or("yes") != "no";
        let files = of("authorizedkeysfile").unwrap_or(".ssh/authorized_keys .ssh/authorized_keys2");

        Self {
            keys: on("pubkeyauthentication"),
            password: on("passwordauthentication") || on("kbdinteractiveauthentication"),
            root: of("permitrootlogin").unwrap_or("prohibit-password").to_owned(),
            key_files: files.split_whitespace().filter(|f| *f != "none").map(str::to_owned).collect(),
        }
    }

    /// Whether `uid` may use a key, and a password.
    fn allows(&self, uid: u32) -> (bool, bool) {
        match (uid, self.root.as_str()) {
            (1.., _) | (0, "yes") => (self.keys, self.password),
            (0, "no") => (false, false),
            (0, _) => (self.keys, false),
        }
    }
}

/// One line of `/etc/passwd`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Account {
    name: String,
    uid: u32,
    home: PathBuf,
}

fn account(line: &str) -> Option<Account> {
    let f: Vec<&str> = line.split(':').collect();

    Some(Account { name: (*f.first()?).to_owned(), uid: f.get(2)?.parse().ok()?, home: PathBuf::from(f.get(5)?) })
}

/// Where `sshd` looks for the keys of `a`.
fn key_file(pattern: &str, a: &Account) -> PathBuf {
    let path = pattern
        .replace("%h", &a.home.to_string_lossy())
        .replace("%u", &a.name)
        .replace("%U", &a.uid.to_string())
        .replace("%%", "%");

    // A relative path is in the home folder; `join` keeps an absolute one.
    a.home.join(path)
}

fn count_keys(text: &str) -> u32 {
    let keys = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));

    u32::try_from(keys.count()).unwrap_or(u32::MAX)
}

/// Whether `/etc/shadow` has a password for `name` that can match: a locked
/// or missing one starts with `!` or `*`.
fn has_password(shadow: &str, name: &str) -> bool {
    let hash = shadow.lines().find_map(|l| {
        let mut f = l.split(':');

        (f.next() == Some(name)).then(|| f.next().unwrap_or("").to_owned())
    });

    hash.is_some_and(|h| h.starts_with('$') || (h.len() == 13 && !h.starts_with(['!', '*'])))
}

/// Reads this node. Root only (the helper).
#[cfg(unix)]
pub async fn gather() -> crate::error::AgentResult<Vec<DirectLogin>> {
    use crate::error::AgentError;

    let read = |p: &'static str| async move { tokio::fs::read_to_string(p).await.map_err(|e| AgentError::io(p, e)) };
    let (passwd, shadow) = (read("/etc/passwd").await?, read("/etc/shadow").await?);
    let sshd = Sshd::parse(&settings().await);
    let logins = crate::terminal_accounts::gather().await;
    let mut out = Vec::new();

    for a in passwd.lines().filter_map(account).filter(|a| logins.contains(&a.name)) {
        let (by_key, by_password) = sshd.allows(a.uid);
        let mut keys = 0;

        if by_key {
            for pattern in &sshd.key_files {
                keys += keys_in(key_file(pattern, &a)).await;
            }
        }

        let password = by_password && has_password(&shadow, &a.name);

        if keys > 0 || password {
            out.push(DirectLogin { name: a.name, keys, password });
        }
    }

    Ok(out)
}

/// What `sshd` says about itself; empty when it cannot, which then counts as
/// its defaults.
#[cfg(unix)]
async fn settings() -> String {
    for sshd in ["/usr/sbin/sshd", "/usr/bin/sshd", "/usr/local/sbin/sshd"] {
        let asked = tokio::process::Command::new(sshd).arg("-T").kill_on_drop(true).output();

        if let Ok(Ok(out)) = tokio::time::timeout(std::time::Duration::from_secs(5), asked).await
            && out.status.success()
        {
            return String::from_utf8_lossy(&out.stdout).into_owned();
        }
    }

    String::new()
}

/// `O_NONBLOCK`: opening a pipe that somebody put there must not hang.
#[cfg(unix)]
fn nonblocking() -> i32 {
    rustix::fs::OFlags::NONBLOCK.bits().cast_signed()
}

/// The keys in one file. The owner of the home folder chooses what is there,
/// so anything but a plain file of a sensible size is not read.
#[cfg(unix)]
async fn keys_in(path: PathBuf) -> u32 {
    use tokio::io::AsyncReadExt as _;

    let mut open = tokio::fs::OpenOptions::new();
    open.read(true).custom_flags(nonblocking());

    let Ok(file) = open.open(&path).await else { return 0 };

    if !file.metadata().await.is_ok_and(|m| m.is_file()) {
        return 0;
    }

    let mut text = String::new();

    // Not text: `sshd` finds no key in it either.
    file.take(LARGEST).read_to_string(&mut text).await.map_or(0, |_| count_keys(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_sshd_allows() {
        let s = Sshd::parse(
            "port 22\npermitrootlogin without-password\npubkeyauthentication yes\npasswordauthentication no\n\
             kbdinteractiveauthentication no\nauthorizedkeysfile .ssh/authorized_keys /etc/ssh/keys/%u\n",
        );
        assert_eq!((s.allows(1000), s.allows(0)), ((true, false), (true, false)));
        let a = account("ann:x:1000:1000::/home/ann:/bin/bash").unwrap();
        let files: Vec<_> = s.key_files.iter().map(|f| key_file(f, &a)).collect();
        assert_eq!(files, [PathBuf::from("/home/ann/.ssh/authorized_keys"), PathBuf::from("/etc/ssh/keys/ann")]);

        // Nothing known: the defaults of OpenSSH.
        let unknown = Sshd::parse("");
        assert_eq!((unknown.allows(1000), unknown.allows(0)), ((true, true), (true, false)));
        assert_eq!(Sshd::parse("permitrootlogin no").allows(0), (false, false));
        assert!(Sshd::parse("authorizedkeysfile none").key_files.is_empty());
    }

    #[test]
    fn keys_and_passwords_that_work() {
        assert_eq!(count_keys("# ann's laptop\n\nssh-ed25519 AAAA ann\n  ecdsa-sha2-nistp256 AAAA\n"), 2);
        let shadow = "root:*:1::\nann:$y$j9T$salt$hash:1::\nbob:!$6$salt$hash:1::\nsvc:!!:1::\nnew::1::\n";
        let with: Vec<&str> =
            ["root", "ann", "bob", "svc", "new", "gone"].into_iter().filter(|n| has_password(shadow, n)).collect();
        assert_eq!(with, ["ann"]);
    }
}
