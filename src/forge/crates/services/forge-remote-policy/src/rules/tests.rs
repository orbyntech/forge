use forge_core::login_grants::{Grantee, NodeAccounts, PrivilegedAccount};
use forge_core::remote_rules::{Calendar, RemoteRule, RuleAccounts, RuleHours, RuleMatch, RuleResult};
use forge_core::{
    DomainResult, EntityRef, EnvironmentId, GroupId, RemoteRuleId, ResourceRef, ServerId, Timestamp, UserId,
    WorkspaceId,
};

use super::*;
use crate::commands::{Sent, analyse};

/// Hours that hold from 1000 on, whatever they say.
#[derive(Debug)]
struct From1000;

impl Calendar for From1000 {
    fn covers(&self, _: &RuleHours, at: Timestamp) -> DomainResult<bool> {
        Ok(at.0 >= 1_000)
    }
}

struct World {
    workspace: WorkspaceId,
    environment: EnvironmentId,
    node: ResourceRef,
    /// Of what runs on the node.
    environments: Vec<ResourceRef>,
    accounts: NodeAccounts,
    user: UserId,
    groups: Vec<GroupId>,
    protected: bool,
    at: i64,
}

fn world() -> World {
    let (workspace, environment) = (WorkspaceId::new(), EnvironmentId::new());
    let env = EntityRef::new(forge_core::EntityKind::Environment, environment);
    let deploy = PrivilegedAccount { name: "deploy".into(), why: vec!["group docker".into()] };

    World {
        workspace,
        environment,
        node: ResourceRef::new(EntityRef::server(ServerId::new()), vec![env, EntityRef::workspace(workspace)]),
        environments: Vec::new(),
        accounts: NodeAccounts { logins: vec!["app".into(), "deploy".into()], privileged: Some(vec![deploy]) },
        user: UserId::new(),
        groups: vec![GroupId::new()],
        protected: true,
        at: 0,
    }
}

impl World {
    fn rule(&self, name: &str, matches: RuleMatch, result: RuleResult) -> RemoteRule {
        RemoteRule {
            id: RemoteRuleId::new(),
            workspace_id: self.workspace,
            name: name.into(),
            enabled: true,
            scope: EntityRef::workspace(self.workspace),
            protected_only: false,
            who: Vec::new(),
            accounts: RuleAccounts::Any,
            hours: None,
            matches,
            result,
            approvers: u8::from(result == RuleResult::Approve),
            approver_group: None,
            keep_output: false,
            created_by: "test".into(),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        }
    }

    fn judge(&self, rules: &[RemoteRule], account: &str, attempt: Attempt<'_>) -> Verdict {
        let place = Place {
            node: &self.node,
            environments: &self.environments,
            protected: self.protected,
            accounts: &self.accounts,
            user: self.user,
            groups: &self.groups,
            account,
            at: Timestamp(self.at),
        };

        decide(rules, attempt, &place, &From1000).unwrap()
    }

    fn line(&self, rules: &[RemoteRule], account: &str, text: &str) -> Verdict {
        let analysis = analyse(Sent::Line(text));

        self.judge(rules, account, Attempt::Command(Line { text, analysis: &analysis }))
    }
}

fn program(names: &[&str], arguments: Option<&str>) -> RuleMatch {
    RuleMatch::Program {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        arguments: arguments.map(str::to_owned),
    }
}

/// `systemctl status` is allowed and everything else needs an approval.
fn only_status(w: &World) -> Vec<RemoteRule> {
    vec![
        w.rule("look", program(&["systemctl"], Some(r"status( [\w@.-]+)*")), RuleResult::Allow),
        w.rule("rest", RuleMatch::Unknown, RuleResult::Approve),
    ]
}

#[test]
fn without_a_rule_everything_is_free() {
    let w = world();
    assert_eq!(w.line(&[], "root", "sh -c 'rm -rf /srv'").result, RuleResult::Allow);
}

#[test]
fn only_what_a_rule_names_exactly_is_allowed() {
    let w = world();
    let rules = only_status(&w);

    for line in ["systemctl status nginx", "/usr/bin/systemctl status nginx", "systemctl status a; systemctl status b"]
    {
        assert_eq!(w.line(&rules, "app", line).result, RuleResult::Allow, "{line}");
    }

    for line in [
        "systemctl restart nginx",
        "systemctl status nginx; id",
        "systemctl status nginx && systemctl restart nginx",
        "systemctl status nginx | tee /etc/cron.d/x",
        "systemctl status nginx\nid",
        "systemctl status 'nginx; id'",
        "systemctl status $(id)",
        "systemctl status `id`",
        "systemctl --host=other status nginx",
        "sh -c 'systemctl status nginx'",
        "env X=1 systemctl status nginx",
        "X=1 systemctl status nginx",
        "/tmp/systemctl status nginx",
        "sudo -s systemctl status nginx",
        "xargs systemctl status",
        "\u{455}ystemctl status nginx",
        "systemctl status nginx > /etc/hosts",
        "systemctl\\ status nginx",
    ] {
        assert_eq!(w.line(&rules, "app", line).result, RuleResult::Approve, "{line}");
    }
}

/// Order never matters: the strictest rule counts.
#[test]
fn the_strictest_rule_wins_in_any_order() {
    let w = world();
    let mut rules = vec![
        w.rule("block", program(&["rm"], Some(r"-\w*r")), RuleResult::Block),
        w.rule("allow", program(&["rm"], None), RuleResult::Allow),
        w.rule("reason", RuleMatch::Any, RuleResult::Reason),
        w.rule("exact", RuleMatch::Exact { command: "rm -rf /srv/old".into() }, RuleResult::Allow),
    ];

    for _ in 0..rules.len() {
        rules.rotate_left(1);
        let v = w.line(&rules, "app", "rm -rf /srv/old");
        assert_eq!((v.result, v.because().as_str()), (RuleResult::Block, "\"block\""));
        assert_eq!(v.matched.len(), 4);
        let v = w.line(&rules, "app", "rm a.log");
        assert!(v.result == RuleResult::Reason && v.reason);
    }
}

#[test]
fn a_strict_rule_reaches_into_launchers() {
    let w = world();
    let rules = [w.rule("block", program(&["rm"], Some(r"(^|\s)-\w*[rR]")), RuleResult::Block)];

    for line in [
        "sh -c 'cd /srv && rm -rf shop'",
        "sudo rm -rf /srv",
        "sudo -u app sh -c \"rm -fr /srv\"",
        "ls | xargs rm -r",
        "find . -exec rm -r {} +",
        "true; rm -r /srv",
    ] {
        assert_eq!(w.line(&rules, "app", line).result, RuleResult::Block, "{line}");
    }

    assert_eq!(w.line(&rules, "app", "rm a.log").result, RuleResult::Allow);
    assert_eq!(w.line(&rules, "app", "echo rm -r").result, RuleResult::Allow);
}

#[test]
fn an_exact_command_is_known_even_when_it_starts_a_shell() {
    let w = world();
    let line = "sh -c 'cat /proc/loadavg'";
    let rules = [
        w.rule("this one", RuleMatch::Exact { command: line.into() }, RuleResult::Allow),
        w.rule("rest", RuleMatch::Unknown, RuleResult::Block),
    ];
    assert_eq!(w.line(&rules, "app", line).result, RuleResult::Allow);
    assert_eq!(w.line(&rules, "app", "sh -c 'cat /proc/loadavg '").result, RuleResult::Block);
}

#[test]
fn accounts_count_with_what_sudo_changes_them_to() {
    let w = world();
    let root =
        RemoteRule { accounts: RuleAccounts::Privileged, ..w.rule("root", RuleMatch::Unknown, RuleResult::Approve) };
    let db = RemoteRule {
        accounts: RuleAccounts::Named(vec!["db".into()]),
        ..w.rule("db", program(&["pg_dump"], None), RuleResult::Reason)
    };
    let rules = [root, db];

    for (account, line, expected) in [
        ("app", "make-report", RuleResult::Allow),
        ("root", "make-report", RuleResult::Approve),
        // Root in practice: it can use Docker.
        ("deploy", "make-report", RuleResult::Approve),
        // The node does not say what this account is.
        ("other", "make-report", RuleResult::Approve),
        ("app", "sudo make-report", RuleResult::Approve),
        ("app", "sudo -u app make-report", RuleResult::Allow),
        ("app", "make-report; sudo id", RuleResult::Approve),
        ("db", "pg_dump shop", RuleResult::Reason),
        ("app", "sudo -u db pg_dump shop", RuleResult::Reason),
        ("app", "pg_dump shop", RuleResult::Allow),
    ] {
        assert_eq!(w.line(&rules, account, line).result, expected, "{account}: {line}");
    }
}

#[test]
fn a_rule_holds_only_where_for_whom_and_when_it_says() {
    let mut w = world();
    let base = || w.rule("block", RuleMatch::Any, RuleResult::Block);
    let environment = |id| EntityRef::new(forge_core::EntityKind::Environment, id);
    let hours =
        RuleHours { days: vec![], start: "00:00".parse().unwrap(), end: "01:00".parse().unwrap(), zone: "UTC".into() };

    let cases = [
        (RemoteRule { enabled: false, ..base() }, false),
        (RemoteRule { scope: environment(w.environment), ..base() }, true),
        (RemoteRule { scope: environment(EnvironmentId::new()), ..base() }, false),
        (RemoteRule { scope: w.node.entity.clone(), ..base() }, true),
        (RemoteRule { scope: EntityRef::server(ServerId::new()), ..base() }, false),
        (RemoteRule { who: vec![Grantee::User(w.user)], ..base() }, true),
        (RemoteRule { who: vec![Grantee::Group(w.groups[0])], ..base() }, true),
        (RemoteRule { who: vec![Grantee::User(UserId::new()), Grantee::Group(GroupId::new())], ..base() }, false),
        (RemoteRule { hours: Some(hours.clone()), ..base() }, false),
    ];

    for (rule, blocks) in cases {
        assert_eq!(w.line(std::slice::from_ref(&rule), "app", "id").result == RuleResult::Block, blocks, "{rule:?}");
    }

    let later = RemoteRule { hours: Some(hours), ..base() };
    let guarded = RemoteRule { protected_only: true, ..base() };
    assert_eq!(w.line(std::slice::from_ref(&guarded), "app", "id").result, RuleResult::Block);
    w.at = 1_000;
    w.protected = false;
    assert_eq!(w.line(&[later], "app", "id").result, RuleResult::Block);
    assert_eq!(w.line(&[guarded], "app", "id").result, RuleResult::Allow);
}

/// A node of a cluster has no environment of its own: what runs on it counts.
#[test]
fn an_environment_reaches_the_nodes_its_services_run_on() {
    let mut w = world();
    let environment = |id| EntityRef::new(forge_core::EntityKind::Environment, id);
    let on = |id| ResourceRef::new(environment(id), vec![EntityRef::workspace(w.workspace)]);
    let (production, staging) = (EnvironmentId::new(), EnvironmentId::new());
    let both = vec![on(production), on(staging)];
    let only = vec![on(staging)];
    w.node = ResourceRef::new(w.node.entity.clone(), vec![EntityRef::workspace(w.workspace)]);

    let block = RemoteRule { scope: environment(production), ..w.rule("b", RuleMatch::Any, RuleResult::Block) };
    assert_eq!(w.line(std::slice::from_ref(&block), "app", "id").result, RuleResult::Allow);
    w.environments = both.clone();
    assert_eq!(w.line(&[block], "app", "id").result, RuleResult::Block);

    // What staging allows is not allowed where production runs as well.
    let look = program(&["uptime"], None);
    let allow =
        RemoteRule { scope: environment(staging), keep_output: true, ..w.rule("look", look, RuleResult::Allow) };
    let rules = [allow, w.rule("rest", RuleMatch::Unknown, RuleResult::Approve)];
    let v = w.line(&rules, "app", "uptime");
    assert!(v.result == RuleResult::Approve && v.keep_output, "{v:?}");
    w.environments = only;
    assert_eq!(w.line(&rules, "app", "uptime").result, RuleResult::Allow);
}

#[test]
fn shells_have_rules_of_their_own() {
    let w = world();
    let rules = [
        w.rule("commands", RuleMatch::Unknown, RuleResult::Block),
        RemoteRule {
            accounts: RuleAccounts::Privileged,
            approvers: 2,
            ..w.rule("root shell", RuleMatch::Shell, RuleResult::Approve)
        },
        w.rule("container", RuleMatch::Container, RuleResult::Reason),
    ];

    assert_eq!(w.judge(&rules, "app", Attempt::Shell).result, RuleResult::Allow);
    let v = w.judge(&rules, "root", Attempt::Shell);
    assert_eq!((v.result, v.needs[0].approvers), (RuleResult::Approve, 2));
    assert_eq!(w.judge(&rules, "", Attempt::Container(None)).result, RuleResult::Reason);

    let analysis = analyse(Sent::Line("id"));
    let line = Line { text: "id", analysis: &analysis };
    assert_eq!(w.judge(&rules, "", Attempt::Container(Some(line))).result, RuleResult::Block);
}

#[test]
fn every_approval_rule_has_its_own_need() {
    let w = world();
    let group = GroupId::new();
    let rules = [
        w.rule("one", RuleMatch::Any, RuleResult::Approve),
        RemoteRule {
            approvers: 2,
            approver_group: Some(group),
            ..w.rule("two", program(&["rm"], None), RuleResult::Approve)
        },
    ];
    let v = w.line(&rules, "app", "rm a");
    let needs: Vec<_> = v.needs.iter().map(|n| (n.rule.as_str(), n.approvers, n.group)).collect();
    assert_eq!(needs, [("one", 1, None), ("two", 2, Some(group))]);
}

/// The examples come switched off; switched on, they say what the docs do.
#[test]
fn the_examples_say_what_they_promise() {
    let mut w = world();
    let mut rules = example_rules(w.workspace, "test", Timestamp(0));
    assert!(rules.iter().all(|r| !r.enabled && r.check().is_ok()));
    rules.iter_mut().for_each(|r| r.enabled = true);

    // The command, then the result in staging and in a protected environment.
    for (account, line, staging, protected) in [
        ("app", "df -h", RuleResult::Allow, RuleResult::Allow),
        ("root", "systemctl status nginx", RuleResult::Allow, RuleResult::Allow),
        ("root", "docker logs --tail 50 shop-web", RuleResult::Allow, RuleResult::Allow),
        ("root", "journalctl -u nginx", RuleResult::Allow, RuleResult::Allow),
        ("app", "sudo systemctl restart nginx", RuleResult::Reason, RuleResult::Approve),
        ("root", "apt-get install jq", RuleResult::Reason, RuleResult::Approve),
        ("root", "rm -rf /srv/old", RuleResult::Approve, RuleResult::Approve),
        ("root", "docker volume rm shop_data", RuleResult::Approve, RuleResult::Approve),
        ("root", "make-report", RuleResult::Reason, RuleResult::Approve),
        ("app", "make-report", RuleResult::Allow, RuleResult::Allow),
        ("root", "mkfs.ext4 /dev/sdb1", RuleResult::Block, RuleResult::Block),
        ("root", "dd if=/dev/zero of=/dev/sda", RuleResult::Block, RuleResult::Block),
        ("root", "sh -c 'systemctl stop forge-agent'", RuleResult::Block, RuleResult::Block),
    ] {
        for (is_protected, expected) in [(false, staging), (true, protected)] {
            w.protected = is_protected;
            let v = w.line(&rules, account, line);
            assert_eq!(v.result, expected, "{line} (protected: {is_protected}): {:?}", v.matched);
        }
    }

    w.protected = true;
    let most = |line| w.line(&rules, "root", line).needs.iter().map(|n| n.approvers).max();
    assert_eq!(most("rm -rf /srv/old"), Some(2));
    assert_eq!(most("systemctl restart nginx"), Some(1));
}

#[test]
fn a_pattern_that_cannot_be_read_is_an_error_and_not_a_pass() {
    let w = world();
    let rule = w.rule("broken", program(&["rm"], Some("(")), RuleResult::Block);
    let analysis = analyse(Sent::Line("rm a"));
    let place = Place {
        node: &w.node,
        environments: &[],
        protected: false,
        accounts: &w.accounts,
        user: w.user,
        groups: &[],
        account: "app",
        at: Timestamp(0),
    };
    let attempt = Attempt::Command(Line { text: "rm a", analysis: &analysis });
    assert!(decide(&[rule], attempt, &place, &From1000).is_err());
}
