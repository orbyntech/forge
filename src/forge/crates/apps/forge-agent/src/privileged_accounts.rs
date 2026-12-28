//! Accounts that are root in practice (D-333).
//!
//! An account with a full `sudo` rule, or in a group such as `docker`, can
//! do anything on the node. The agent's facts name them
//! (`privileged_accounts`), so that a login grant for "any account" does not
//! cover them. Only the helper (root) can tell; without its answer the node
//! says nothing and such a grant covers no account.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::login_grants::PrivilegedAccount;

/// Groups whose members can become root without `sudo`.
const ROOT_GROUPS: [&str; 6] = ["docker", "lxd", "incus-admin", "libvirt", "disk", "root"];

/// Whether the output of `sudo -l -U <account>` has a rule that runs every
/// command as root.
#[must_use]
pub fn full_sudo(listing: &str) -> bool {
    listing.lines().any(|line| {
        // `    (ALL : ALL) NOPASSWD: ALL`
        let Some((run_as, commands)) = line.trim().strip_prefix('(').and_then(|l| l.split_once(')')) else {
            return false;
        };

        let users = run_as.split_once(':').map_or(run_as, |(users, _)| users);
        let as_root = users.split(',').any(|u| matches!(u.trim(), "ALL" | "root" | "#0"));

        as_root && commands.split([',', ' ']).any(|c| c.trim() == "ALL")
    })
}

/// The [`ROOT_GROUPS`] `account` is in, as a member or as its own group.
fn root_groups(account: &str, passwd: &str, group: &str) -> Vec<String> {
    let fields = |l: &str| l.split(':').map(str::to_owned).collect::<Vec<_>>();
    let user = passwd.lines().map(fields).find(|f| f.len() >= 7 && f[0] == account);
    let gid = user.as_ref().map(|f| f[3].clone());

    group
        .lines()
        .map(fields)
        .filter(|f| f.len() >= 4 && ROOT_GROUPS.contains(&f[0].as_str()))
        .filter(|f| gid.as_ref() == Some(&f[2]) || f[3].split(',').any(|m| m.trim() == account))
        .map(|f| f[0].clone())
        .collect()
}

/// Which of `accounts` are root in practice. `sudo` names those with a full
/// `sudo` rule.
#[must_use]
pub fn privileged(accounts: &[String], passwd: &str, group: &str, sudo: &BTreeSet<String>) -> Vec<PrivilegedAccount> {
    let uid0: BTreeSet<String> =
        crate::terminal_accounts::parse_passwd(passwd).into_iter().filter(|e| e.uid == 0).map(|e| e.name).collect();
    let mut out: BTreeMap<&str, Vec<String>> = BTreeMap::new();

    for a in accounts {
        if uid0.contains(a) {
            out.entry(a).or_default().push("root".into());
            continue;
        }

        if sudo.contains(a) {
            out.entry(a).or_default().push("sudo".into());
        }

        let groups = root_groups(a, passwd, group);

        if !groups.is_empty() {
            out.entry(a).or_default().extend(groups);
        }
    }

    out.into_iter().map(|(name, why)| PrivilegedAccount { name: name.to_owned(), why }).collect()
}

/// Reads this node's accounts and rules. Root only (the helper).
#[cfg(unix)]
pub async fn gather() -> crate::error::AgentResult<Vec<PrivilegedAccount>> {
    use crate::error::AgentError;

    let read = |p: &'static str| async move { tokio::fs::read_to_string(p).await.map_err(|e| AgentError::io(p, e)) };
    let (passwd, group) = (read("/etc/passwd").await?, read("/etc/group").await?);
    let accounts = crate::terminal_accounts::gather().await;
    let mut sudo = BTreeSet::new();

    for a in accounts.iter().filter(|a| *a != "root") {
        if has_full_sudo(a).await {
            sudo.insert(a.clone());
        }
    }

    Ok(privileged(&accounts, &passwd, &group, &sudo))
}

/// Asks `sudo` itself, which knows groups, aliases and included files. When
/// it cannot say, the account counts as privileged.
#[cfg(unix)]
async fn has_full_sudo(account: &str) -> bool {
    let asked = tokio::process::Command::new("sudo")
        .args(["-n", "-l", "-U", account])
        .env("LC_ALL", "C")
        .kill_on_drop(true)
        .output();

    match tokio::time::timeout(std::time::Duration::from_secs(5), asked).await {
        // sudo is not installed.
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => false,
        Ok(Ok(out)) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let refused = String::from_utf8_lossy(&out.stderr);

            if text.contains("may run the following commands") {
                full_sudo(&text)
            } else {
                !text.contains("not allowed to run sudo") && !refused.contains("not allowed to run sudo")
            }
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "\
root:x:0:0:root:/root:/bin/bash
toor:x:0:0::/root:/bin/bash
dev:x:1000:1000::/home/dev:/bin/bash
ops:x:1001:1001::/home/ops:/bin/bash
builder:x:1002:1002::/home/builder:/bin/bash
image:x:1003:999::/home/image:/bin/bash
";
    const GROUP: &str = "root:x:0:\ndisk:x:6:\ndocker:x:999:builder,ghost\ndev:x:1000:\nsudo:x:27:ops\n";

    #[test]
    fn sudo_rules_that_equal_root() {
        for full in [
            "User ops may run the following commands on lab-a:\n    (ALL : ALL) ALL\n",
            "    (ALL) NOPASSWD: ALL",
            "    (root) NOPASSWD: ALL",
            "    (ALL, !root) ALL",
            "    (root) SETENV: NOPASSWD: ALL, !/usr/bin/su",
        ] {
            assert!(full_sudo(full), "{full}");
        }

        for limited in [
            "",
            "    (root) NOPASSWD: /usr/bin/systemctl restart shop",
            "    (postgres) NOPASSWD: ALL",
            "User dev is not allowed to run sudo on lab-a.",
            "    env_reset, secure_path=/usr/bin\\:/ALL",
        ] {
            assert!(!full_sudo(limited), "{limited}");
        }
    }

    #[test]
    fn accounts_that_are_root_in_practice_and_why() {
        let accounts = ["root", "toor", "dev", "ops", "builder", "image"].map(str::to_owned);
        let got = privileged(&accounts, PASSWD, GROUP, &BTreeSet::from(["ops".to_owned()]));
        let names: Vec<(&str, String)> = got.iter().map(|p| (p.name.as_str(), p.why.join(","))).collect();
        let want = [("builder", "docker"), ("image", "docker"), ("ops", "sudo"), ("root", "root"), ("toor", "root")];
        assert_eq!(names, want.map(|(n, w)| (n, w.to_owned())));
    }
}
