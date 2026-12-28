//! Terminals and their commands (migration 0027).

use forge_core::activity::NamedRef;
use forge_core::command_log::*;
use forge_core::*;
use forge_store::Store;

fn session(id: &str, at: i64) -> TerminalSession {
    TerminalSession {
        id: id.into(),
        workspace_id: WorkspaceId::new(),
        user_id: UserId::new(),
        person: "ann".into(),
        kind: SessionKind::Terminal,
        client: "console".into(),
        node: NamedRef::new(ServerId::new(), "lab-a"),
        login: "root".into(),
        container: None,
        service: None,
        environments: vec![NamedRef::new("e1", "staging")],
        recorded: true,
        started_at: Timestamp(at),
        ended_at: None,
        source_ip: None,
        login_grant: None,
        approval: None,
        sent: None,
        outcome: None,
    }
}

fn command(session: &str, n: i64, text: &str, typed: bool) -> TerminalCommand {
    TerminalCommand {
        id: format!("{session}-r-{n:012}"),
        session_id: session.into(),
        at: Timestamp(n),
        command: text.into(),
        directory: "/srv".into(),
        account: "root".into(),
        typed,
        truncated: false,
        skipped: 2,
    }
}

#[tokio::test]
async fn terminals_and_commands_are_filtered_paged_and_swept() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let (a, b) = (session("a", 1), session("b", 2));
    s.add_session(&a).await.unwrap();
    s.add_session(&b).await.unwrap();
    assert_eq!(s.get_session("a").await.unwrap(), Some(a.clone()));

    for c in [command("a", 3, "Echo 100%", true), command("a", 4, "echo 1000", false), command("b", 4, "ls", true)] {
        assert!(s.add_command(&c).await.unwrap());
        assert!(!s.add_command(&c).await.unwrap(), "sent twice, stored once");
    }

    let all = CommandLogFilter::default();
    let read = async |f: &CommandLogFilter, limit| {
        s.commands(f, limit).await.unwrap().into_iter().map(|c| c.command.command).collect::<Vec<_>>()
    };
    assert_eq!(read(&all, 10).await, ["ls", "echo 1000", "Echo 100%"]);

    // Text is taken literally, in any case.
    assert_eq!(read(&CommandLogFilter { text: Some("echo 100%".into()), ..all.clone() }, 10).await, ["Echo 100%"]);
    assert_eq!(read(&CommandLogFilter { typed: true, ..all.clone() }, 10).await, ["ls", "Echo 100%"]);
    assert_eq!(read(&CommandLogFilter { user: Some(b.user_id), ..all.clone() }, 10).await, ["ls"]);
    assert_eq!(read(&CommandLogFilter { environment: Some("e1".into()), ..all.clone() }, 10).await.len(), 3);
    assert!(read(&CommandLogFilter { environment: Some("e".into()), ..all.clone() }, 10).await.is_empty());

    // Two commands in the same millisecond: no page skips one.
    let first = s.commands(&all, 1).await.unwrap().remove(0);
    let next = CommandLogFilter { before: Some((first.command.at, first.command.id)), ..all.clone() };
    assert_eq!(read(&next, 10).await, ["echo 1000", "Echo 100%"]);

    // A restart ends what was open before it.
    assert_eq!(s.end_sessions_before(Timestamp(2)).await.unwrap(), 1);
    assert_eq!(s.get_session("a").await.unwrap().unwrap().ended_at, Some(Timestamp(2)));
    assert_eq!(s.get_session("b").await.unwrap().unwrap().ended_at, None);

    // Old commands go, then the ended terminals they belong to.
    s.sweep_commands(Timestamp(5)).await.unwrap();
    assert!(read(&all, 10).await.is_empty());
    let left: Vec<String> = s.sessions(&all, 10).await.unwrap().into_iter().map(|x| x.id).collect();
    assert_eq!(left, ["b"], "an open terminal stays");
}
