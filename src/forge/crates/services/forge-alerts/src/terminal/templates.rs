//! Ready-made terminal rules.

use forge_core::alerts::{ScopeKind, Severity};

use super::{
    BREAK_GLASS, Field, Op, REMOTE_REQUEST, TERMINAL_COMMAND, TERMINAL_OPEN, TerminalCondition, TerminalRule,
    UNRECORDED,
};
use crate::catalog::{AlertTemplate, Place, TemplateSpec};

/// Environment names that mean production.
const PRODUCTION: &str = r"(?i)\b(prod|production|prd|live)\b";

fn matches(field: Field, pattern: &str) -> TerminalCondition {
    TerminalCondition { field, op: Op::Matches, pattern: pattern.to_owned() }
}

struct Text {
    id: &'static str,
    name: &'static str,
    description: &'static str,
}

fn template(t: &Text, severity: Severity, conditions: Vec<TerminalCondition>) -> AlertTemplate {
    let of_command = conditions.iter().any(|c| c.field == Field::Command);
    let subject = if of_command { TERMINAL_COMMAND } else { TERMINAL_OPEN };

    about(subject, t, severity, conditions)
}

fn about(subject: &str, t: &Text, severity: Severity, conditions: Vec<TerminalCondition>) -> AlertTemplate {
    AlertTemplate {
        id: t.id.into(),
        place: Place::Node,
        name: t.name.into(),
        description: t.description.into(),
        severity,
        subject: subject.into(),
        scope: ScopeKind::Servers,
        spec: TemplateSpec::Terminal(TerminalRule {
            conditions,
            include_started: false,
            show_command: false,
            quiet_minutes: 15,
        }),
    }
}

/// Every terminal template.
pub(crate) fn templates() -> Vec<AlertTemplate> {
    let command = |pattern: &str| vec![matches(Field::Command, pattern)];

    vec![
        about(
            REMOTE_REQUEST,
            &Text {
                id: "remote-request",
                name: "Approval needed",
                description: "Somebody waits for an approval to run a command or open a shell on a node.",
            },
            Severity::Warning,
            Vec::new(),
        ),
        about(
            BREAK_GLASS,
            &Text {
                id: "break-glass",
                name: "Break-glass used",
                description: "Somebody went past the approvals in an emergency. Open until somebody else reviewed it.",
            },
            Severity::Critical,
            Vec::new(),
        ),
        about(
            UNRECORDED,
            &Text {
                id: "terminal-unrecorded",
                name: "Session not recorded",
                description: "A session that should be recorded is not: the recording failed or reached its limit.",
            },
            Severity::Major,
            Vec::new(),
        ),
        template(
            &Text {
                id: "terminal-production",
                name: "Terminal in production",
                description: "Somebody opens a terminal where production runs: an environment named prod, production, prd or live.",
            },
            Severity::Info,
            vec![matches(Field::Environment, PRODUCTION)],
        ),
        template(
            &Text {
                id: "terminal-root",
                name: "Terminal as root",
                description: "Somebody opens a terminal on a node as root.",
            },
            Severity::Warning,
            vec![matches(Field::Login, "^root$")],
        ),
        template(
            &Text {
                id: "command-destructive",
                name: "Destructive command",
                description: "Deletes folders, formats or overwrites disks, or removes Docker data.",
            },
            Severity::Major,
            command(
                r"\brm\s+(-\S+\s+)*-(\w*[rR]\w*|-recursive)\b|\b(mkfs(\.\w+)?|wipefs|shred|blkdiscard)\b|\bdd\b.*\bof=/dev/|\bdocker\s+(system|volume|image|container)\s+(prune|rm)\b|(?i)\bdrop\s+(database|table)\b",
            ),
        ),
        template(
            &Text {
                id: "command-stops-service",
                name: "Service stopped by hand",
                description: "Stops, disables or kills a service or container, or restarts the node.",
            },
            Severity::Warning,
            command(
                r"\bsystemctl\s+(\S+\s+)*(stop|disable|mask|kill|reboot|poweroff|halt)\b|\bservice\s+\S+\s+stop\b|\bdocker\s+(container\s+)?(stop|kill|rm)\b|\bdocker\s+compose\b.*\b(down|stop|kill)\b|^(sudo\s+(-\S+\s+)*)?(/\S*/)?(reboot|shutdown|poweroff|halt)\b",
            ),
        ),
        template(
            &Text {
                id: "command-access",
                name: "Accounts or access changed",
                description: "Changes users, groups, passwords, sudo rules or authorized SSH keys.",
            },
            Severity::Warning,
            command(
                r"\b(useradd|adduser|usermod|userdel|deluser|groupadd|gpasswd|chpasswd|passwd|visudo)\b|/etc/(sudoers|passwd|shadow)|\bauthorized_keys\b",
            ),
        ),
    ]
}
