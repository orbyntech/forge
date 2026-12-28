use std::sync::atomic::{AtomicI64, Ordering};

use forge_core::activity::NamedRef;
use forge_core::alerts::{AlarmFilter, AlarmState, AlertRepository, AlertRule, RuleScope, Severity};
use forge_core::command_log::*;
use forge_core::ports::TenancyRepository;
use forge_core::*;
use forge_store::Store;
use serde_json::{Value, json};
use std::sync::Arc;

use super::*;

const MIN: i64 = 60_000;

#[derive(Debug)]
struct At(AtomicI64);

impl Clock for At {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }
}

fn session(ws: WorkspaceId) -> TerminalSession {
    TerminalSession {
        id: "a".repeat(32),
        workspace_id: ws,
        user_id: UserId::new(),
        person: "ann".into(),
        kind: SessionKind::Terminal,
        client: "console".into(),
        node: NamedRef::new(ServerId::new(), "lab-a"),
        login: "root".into(),
        container: None,
        service: None,
        environments: vec![NamedRef::new("1", "staging"), NamedRef::new("2", "production")],
        recorded: true,
        started_at: Timestamp(1),
        ended_at: None,
        source_ip: None,
        login_grant: None,
        approval: None,
        sent: None,
        outcome: None,
    }
}

fn command(text: &str, typed: bool) -> TerminalCommand {
    TerminalCommand {
        id: text.into(),
        session_id: "a".repeat(32),
        at: Timestamp(2),
        command: text.into(),
        directory: "/".into(),
        account: "root".into(),
        typed,
        truncated: false,
        skipped: 0,
    }
}

fn rule(ws: WorkspaceId, subject: &str, spec: Value) -> AlertRule {
    AlertRule {
        id: AlertRuleId::new(),
        workspace_id: ws,
        name: "Watched".into(),
        description: String::new(),
        enabled: true,
        severity: Severity::Major,
        scope: RuleScope::Servers { ids: vec![] },
        subject: subject.into(),
        spec,
        revision: 1,
        created_by: Principal::User(UserId::new()),
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    }
}

fn holds(conditions: Value, s: &TerminalSession, c: &TerminalCommand) -> bool {
    let r = TerminalRule::parse(TERMINAL_COMMAND, &json!({ "conditions": conditions })).unwrap();

    r.compile().unwrap().holds(s, Some(c))
}

#[test]
fn every_condition_must_hold() {
    let s = session(WorkspaceId::new());
    let rm = json!({"field": "command", "op": "matches", "pattern": "^rm "});
    let with = |more: Value| holds(json!([rm, more]), &s, &command("rm -r x", true));
    assert!(with(json!({"field": "environment", "op": "matches", "pattern": "^prod"})), "one of the node's");
    assert!(!with(json!({"field": "environment", "op": "not_matches", "pattern": "^prod"})));
    assert!(with(json!({"field": "node", "op": "matches", "pattern": "^lab-"})));
    assert!(with(json!({"field": "person", "op": "not_matches", "pattern": "^bob$"})));
    assert!(!with(json!({"field": "container", "op": "matches", "pattern": "."})), "there is no container");
    assert!(with(json!({"field": "container", "op": "not_matches", "pattern": "."})));
    assert!(!holds(json!([rm]), &s, &command("rm -r x", false)), "started by a script, not asked for");
}

#[test]
fn a_rule_that_cannot_work_is_refused() {
    let parse = |subject, spec: Value| TerminalRule::parse(subject, &spec);
    let on =
        |field: &str, pattern: &str| json!({"conditions": [{"field": field, "op": "matches", "pattern": pattern}]});
    assert!(parse(TERMINAL_COMMAND, on("command", "rm")).is_ok());
    assert!(parse(TERMINAL_OPEN, json!({})).is_ok(), "any terminal");
    assert!(parse(TERMINAL_COMMAND, on("node", "x")).is_err(), "no condition on the command");
    assert!(parse(TERMINAL_OPEN, on("command", "rm")).is_err());
    assert!(parse(TERMINAL_COMMAND, on("command", "(")).unwrap_err().to_string().contains("not a valid regular"));
    assert!(parse(TERMINAL_COMMAND, on("command", "")).is_err());
    assert!(parse(TERMINAL_COMMAND, on("command", r"(\w{1000}){1000}")).is_err(), "too large once compiled");
    assert!(parse(TERMINAL_COMMAND, on("comand", "rm")).is_err());
}

#[test]
fn templates_match_what_they_say() {
    let s = session(WorkspaceId::new());

    for (id, yes, no) in [
        (
            "command-destructive",
            &[
                "rm -rf /srv",
                "sudo rm -r x",
                "rm -fR x",
                "rm --recursive x",
                "mkfs.ext4 /dev/sdb",
                "docker volume rm a",
                "dd if=/dev/zero of=/dev/sda",
                "psql -c 'DROP TABLE users'",
            ][..],
            &["rm a.txt", "rm -f a-r.txt", "ls -r", "docker ps", "dd if=a of=b"][..],
        ),
        (
            "command-stops-service",
            &[
                "systemctl stop shop",
                "sudo systemctl --now disable shop",
                "docker stop web",
                "docker compose down",
                "reboot",
                "sudo /sbin/reboot",
                "sudo -n shutdown -h now",
            ],
            &["systemctl status shop", "docker compose up -d", "cat reboot.log", "journalctl -u stop"],
        ),
        (
            "command-access",
            &["useradd bob", "passwd root", "vi /etc/sudoers.d/x", "tee -a /root/.ssh/authorized_keys"],
            &["ls /etc", "cat users.txt"],
        ),
    ] {
        let t = crate::catalog::template(id).unwrap();
        let spec = serde_json::to_value(&t.spec).unwrap();
        let r = TerminalRule::parse(&t.subject, &spec).unwrap().compile().unwrap();

        for c in yes {
            assert!(r.holds(&s, Some(&command(c, true))), "{id}: {c}");
        }

        for c in no {
            assert!(!r.holds(&s, Some(&command(c, true))), "{id}: {c}");
        }
    }
}

struct Env {
    store: Arc<Store>,
    clock: Arc<At>,
    rules: TerminalRules,
    ws: WorkspaceId,
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap());
    let ws = forge_core::model::Workspace {
        id: WorkspaceId::new(),
        name: "Acme".into(),
        slug: "acme".into(),
        created_at: Timestamp(1),
    };
    store.create_workspace(&ws).await.unwrap();
    let clock = Arc::new(At(AtomicI64::new(MIN)));
    let rules =
        TerminalRules { alerts: store.clone(), state: store.clone(), sessions: store.clone(), clock: clock.clone() };

    Env { store, clock, rules, ws: ws.id, _dir: dir }
}

impl Env {
    async fn alarms(&self) -> Vec<forge_core::alerts::Alarm> {
        self.store.list_alarms(&AlarmFilter::default(), 10).await.unwrap()
    }
}

#[tokio::test]
async fn one_alarm_per_terminal_that_resolves_when_it_goes_quiet() {
    let e = env().await;
    let spec = |show: bool| {
        json!({"conditions": [{"field": "command", "op": "matches", "pattern": "^rm"}],
               "show_command": show, "quiet_minutes": 5})
    };
    let quiet = rule(e.ws, TERMINAL_COMMAND, spec(false));
    e.store.create_rule(&quiet).await.unwrap();

    // A stack's container: the alarm is about the node.
    let s = TerminalSession { service: Some(NamedRef::new(StackId::new(), "shop")), ..session(e.ws) };
    e.rules.ran(&s, &[command("ls", true), command("rm a", true), command("rm b", true)]).await.unwrap();
    e.rules.ran(&s, &[command("rm c", true)]).await.unwrap();
    let alarms = e.alarms().await;
    assert_eq!(alarms.len(), 1, "one alarm, not one per command");
    assert_eq!(alarms[0].resource, EntityRef::new(EntityKind::Server, &s.node.id));
    assert_eq!(alarms[0].fired_value["value"], "ann (root) on lab-a", "the command is not in the alarm by default");
    let events = e.store.alarm_events(alarms[0].id).await.unwrap();
    assert_eq!(events.iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), ["fired", "matched", "matched"]);

    // Another terminal is another alarm.
    let other = TerminalSession { id: "b".repeat(32), ..s.clone() };
    e.rules.ran(&other, &[command("rm d", true)]).await.unwrap();
    assert_eq!(e.alarms().await.len(), 2);

    // The evaluator of measured rules leaves both alone.
    let eval = crate::Evaluator {
        alerts: e.store.clone(),
        state: e.store.clone(),
        source: Arc::new(Nothing),
        resolver: e.store.clone(),
    };
    let pass = eval.pass(Timestamp(2 * MIN)).await.unwrap();
    assert_eq!((pass.invalid_rules, pass.ended), (0, 0));

    e.clock.0.store(5 * MIN, Ordering::SeqCst);
    assert_eq!(e.rules.settle().await.unwrap(), 0);
    e.clock.0.store(7 * MIN, Ordering::SeqCst);
    assert_eq!(e.rules.settle().await.unwrap(), 2);
    assert!(e.alarms().await.iter().all(|a| a.state == AlarmState::Resolved));

    // With the command, when the rule says so.
    let shown = AlertRule { spec: spec(true), revision: 2, ..quiet };
    e.store.update_rule(&shown).await.unwrap();
    e.rules.ran(&s, &[command("rm e", true)]).await.unwrap();
    assert_eq!(e.alarms().await[0].fired_value["value"], "ann (root) on lab-a: rm e");

    // A changed rule starts over; a deleted one leaves nothing firing.
    e.store.update_rule(&AlertRule { revision: 3, ..shown.clone() }).await.unwrap();
    e.rules.settle().await.unwrap();
    assert_eq!(e.alarms().await[0].state, AlarmState::Ended);
    e.rules.ran(&s, &[command("rm f", true)]).await.unwrap();
    assert_eq!(e.alarms().await[0].state, AlarmState::Firing);
    e.store.delete_rule(shown.id).await.unwrap();
    e.rules.settle().await.unwrap();
    assert_eq!(e.alarms().await[0].state, AlarmState::Ended);
}

#[derive(Debug)]
struct Nothing;

#[async_trait::async_trait]
impl crate::SeriesSource for Nothing {
    async fn latest(&self, _: &str) -> DomainResult<Vec<crate::SeriesSample>> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn an_open_terminal_fires_until_it_ends() {
    let e = env().await;
    let root = json!({"conditions": [{"field": "login", "op": "matches", "pattern": "^root$"}]});
    e.store.create_rule(&rule(e.ws, TERMINAL_OPEN, root)).await.unwrap();
    let elsewhere =
        AlertRule { scope: RuleScope::Servers { ids: vec![ServerId::new()] }, ..rule(e.ws, TERMINAL_OPEN, json!({})) };
    e.store.create_rule(&elsewhere).await.unwrap();
    let s = session(e.ws);
    e.store.add_session(&s).await.unwrap();
    e.rules.opened(&TerminalSession { login: "deploy".into(), ..s.clone() }).await.unwrap();
    assert!(e.alarms().await.is_empty());

    e.rules.opened(&s).await.unwrap();
    e.rules.settle().await.unwrap();
    let alarms = e.alarms().await;
    assert_eq!((alarms.len(), alarms[0].state), (1, AlarmState::Firing), "the rule for another node stays silent");

    e.store.end_session(&s.id, Timestamp(9), &Outcome::default()).await.unwrap();
    e.rules.settle().await.unwrap();
    assert_eq!(e.alarms().await[0].state, AlarmState::Resolved);
}

#[tokio::test]
async fn a_request_raises_an_alarm_without_a_rule_and_stays_until_it_is_settled() {
    use forge_core::remote_requests::{RemoteAlarm, RemoteAlarms, RemoteEvent};

    let e = env().await;
    let alarm = RemoteAlarm {
        event: RemoteEvent::Request,
        key: "r1".into(),
        workspace_id: e.ws,
        server_id: Some(ServerId::new()),
        user_id: UserId::new(),
        text: "ann asks to run a command on lab-a".into(),
    };
    e.rules.raise(&alarm).await.unwrap();
    e.rules.raise(&alarm).await.unwrap();
    let made = e.store.list_rules(Some(e.ws)).await.unwrap();
    assert_eq!((made.len(), made[0].subject.as_str()), (1, REMOTE_REQUEST), "made from the template, once");
    assert_eq!((e.alarms().await.len(), e.alarms().await[0].state), (1, AlarmState::Firing));

    // Not by time, and not by the answer to another request.
    e.clock.0.store(60 * 24 * MIN, Ordering::SeqCst);
    e.rules.settle().await.unwrap();
    RemoteAlarms::settle(&e.rules, RemoteEvent::Request, e.ws, "r2", "approved").await.unwrap();
    assert_eq!(e.alarms().await[0].state, AlarmState::Firing);
    RemoteAlarms::settle(&e.rules, RemoteEvent::Request, e.ws, "r1", "approved").await.unwrap();
    assert_eq!(e.alarms().await[0].state, AlarmState::Resolved);

    // Somebody who switched the rule off is left alone.
    e.store.update_rule(&AlertRule { enabled: false, revision: 2, ..made[0].clone() }).await.unwrap();
    e.rules.raise(&RemoteAlarm { key: "r3".into(), ..alarm }).await.unwrap();
    assert_eq!((e.alarms().await.len(), e.store.list_rules(Some(e.ws)).await.unwrap().len()), (1, 1));
}
