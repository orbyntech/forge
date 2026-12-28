//! The example rules an administrator can add. They come switched off, so
//! that adding them changes nothing until each was read.

use forge_core::remote_rules::{RemoteRule, RuleAccounts, RuleMatch, RuleResult};
use forge_core::{EntityRef, RemoteRuleId, Timestamp, WorkspaceId};

struct Example {
    name: &'static str,
    protected_only: bool,
    privileged_only: bool,
    matches: RuleMatch,
    result: RuleResult,
    approvers: u8,
}

fn program(names: &[&str], arguments: Option<&str>) -> RuleMatch {
    RuleMatch::Program {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        arguments: arguments.map(str::to_owned),
    }
}

/// A rule for every node, or only for protected environments.
fn example(name: &'static str, protected_only: bool, matches: RuleMatch, result: RuleResult) -> Example {
    let approvers = u8::from(result == RuleResult::Approve);

    Example { name, protected_only, privileged_only: false, matches, result, approvers }
}

const DISKS: &[&str] =
    &["mkfs", "mkfs.ext4", "mkfs.xfs", "mkfs.btrfs", "wipefs", "blkdiscard", "fdisk", "sfdisk", "parted", "shred"];
const DELETES: &str = r"^(volume|system|image|container|network)\s+(rm|remove|prune)\b|^rm\b";

fn examples() -> Vec<Example> {
    use RuleResult::{Allow, Approve, Block, Reason};

    let looking = r"(status|show|list-units|list-timers|is-active|is-enabled|is-failed|cat)( [\w@.:-]+)*";
    let docker_looking = r"(ps|images|stats|version|info|logs|top|port|inspect)( [\w@.:/=-]+)*";

    vec![
        example(
            "Look at the system",
            false,
            program(
                &["df", "free", "uptime", "id", "whoami", "ps", "ss", "ls", "du", "journalctl", "hostname", "uname"],
                None,
            ),
            Allow,
        ),
        example("Look at services", false, program(&["systemctl"], Some(looking)), Allow),
        example("Look at Docker", false, program(&["docker"], Some(docker_looking)), Allow),
        example(
            "Restart or stop a service",
            true,
            program(&["systemctl", "service"], Some(r"\b(start|stop|restart|reload|kill|mask|disable|isolate)\b")),
            Approve,
        ),
        example(
            "Restart or stop a container",
            true,
            program(&["docker"], Some(r"^(container\s+)?(stop|restart|kill|pause)\b")),
            Approve,
        ),
        example("Restart the node", true, program(&["reboot", "shutdown", "poweroff", "halt"], None), Approve),
        example(
            "Packages, firewall and accounts",
            false,
            program(
                &[
                    "apt",
                    "apt-get",
                    "dpkg",
                    "dnf",
                    "yum",
                    "rpm",
                    "zypper",
                    "ufw",
                    "iptables",
                    "nft",
                    "firewall-cmd",
                    "useradd",
                    "userdel",
                    "usermod",
                    "groupadd",
                    "passwd",
                    "chpasswd",
                    "visudo",
                ],
                None,
            ),
            Reason,
        ),
        example(
            "Packages, firewall and accounts in protected environments",
            true,
            program(
                &[
                    "apt",
                    "apt-get",
                    "dpkg",
                    "dnf",
                    "yum",
                    "rpm",
                    "zypper",
                    "ufw",
                    "iptables",
                    "nft",
                    "firewall-cmd",
                    "useradd",
                    "userdel",
                    "usermod",
                    "groupadd",
                    "passwd",
                    "chpasswd",
                    "visudo",
                ],
                None,
            ),
            Approve,
        ),
        example("Delete folders", false, program(&["rm"], Some(r"(^|\s)-(\w*[rR]\w*|-recursive)\b")), Approve),
        example("Delete Docker data", false, program(&["docker"], Some(DELETES)), Approve),
        example("Drop a database", false, program(&["dropdb"], None), Approve),
        Example {
            approvers: 2,
            ..example(
                "Delete folders in protected environments",
                true,
                program(&["rm"], Some(r"(^|\s)-(\w*[rR]\w*|-recursive)\b")),
                Approve,
            )
        },
        Example {
            approvers: 2,
            ..example(
                "Delete Docker data in protected environments",
                true,
                program(&["docker"], Some(DELETES)),
                Approve,
            )
        },
        Example {
            approvers: 2,
            ..example("Drop a database in protected environments", true, program(&["dropdb"], None), Approve)
        },
        example("Format or overwrite a disk", false, program(DISKS, None), Block),
        example("Overwrite a device", false, program(&["dd"], Some(r"\bof=/dev/")), Block),
        example(
            "Stop the Forge agent",
            false,
            program(
                &["systemctl", "service"],
                Some(r"\b(stop|disable|mask|kill)\b.*\bforge-agent\b|\bforge-agent\b.*\bstop\b"),
            ),
            Block,
        ),
        Example { privileged_only: true, ..example("Anything else as root", false, RuleMatch::Unknown, Reason) },
        Example {
            privileged_only: true,
            ..example("Anything else as root in protected environments", true, RuleMatch::Unknown, Approve)
        },
        Example {
            privileged_only: true,
            ..example("A shell as root in protected environments", true, RuleMatch::Shell, Approve)
        },
    ]
}

/// The example rules for a workspace, all of them switched off.
#[must_use]
pub fn example_rules(workspace: WorkspaceId, by: &str, now: Timestamp) -> Vec<RemoteRule> {
    examples()
        .into_iter()
        .map(|e| RemoteRule {
            id: RemoteRuleId::new(),
            workspace_id: workspace,
            name: e.name.to_owned(),
            enabled: false,
            scope: EntityRef::workspace(workspace),
            protected_only: e.protected_only,
            who: Vec::new(),
            accounts: if e.privileged_only { RuleAccounts::Privileged } else { RuleAccounts::Any },
            hours: None,
            matches: e.matches,
            result: e.result,
            approvers: e.approvers,
            approver_group: None,
            keep_output: false,
            created_by: by.to_owned(),
            created_at: now,
            updated_at: now,
        })
        .collect()
}
