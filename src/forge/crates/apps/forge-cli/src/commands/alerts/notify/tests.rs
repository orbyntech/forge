//! Tests for the notification commands.

use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use serde_json::json;

use super::*;
use crate::appspec::SecretSource;
use crate::commands::alerts::AlertsCmd;
use crate::error::Exit;
use crate::{Cli, Cmd};

const URL: &str = "https://hooks.example.com/services/T000/B000/token";

fn parse(args: &[&str]) -> AlertsCmd {
    let mut all = vec!["forge", "alerts"];
    all.extend_from_slice(args);

    match Cli::try_parse_from(all).map(|c| c.cmd) {
        Ok(Cmd::Alerts(c)) => c,
        other => panic!("{other:?}"),
    }
}

fn refused(args: &[&str]) -> bool {
    let mut all = vec!["forge", "alerts"];
    all.extend_from_slice(args);

    Cli::try_parse_from(all).is_err()
}

fn channel_flags(args: &[&str]) -> ChannelFlags {
    let mut all = vec!["channels", "create"];
    all.extend_from_slice(args);

    match parse(&all) {
        AlertsCmd::Channels(ChannelsCmd::Create { flags }) => flags,
        other => panic!("{other:?}"),
    }
}

fn policy_flags(args: &[&str]) -> PolicyFlags {
    let mut all = vec!["policies", "create"];
    all.extend_from_slice(args);

    match parse(&all) {
        AlertsCmd::Policies(PoliciesCmd::Create { flags }) => flags,
        other => panic!("{other:?}"),
    }
}

fn r(url: Option<&str>, item: Option<&str>) -> Resolved {
    Resolved { url: url.map(str::to_owned), secret_item: item.map(str::to_owned), smtp_password: None }
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn stored_policy() -> PolicyBody {
    PolicyBody {
        name: "Critical to ops".into(),
        enabled: true,
        min_severity: Severity::Critical,
        rules: ids(&["r1"]),
        scope: Some(Scope::Servers { ids: ids(&["s1"]) }),
        events: vec![Event::Fired, Event::Resolved],
        repeat_interval_secs: Some(3600),
        channels: ids(&["c1", "c2"]),
        email_channel: None,
        email_users: vec![],
        email_roles: vec![],
    }
}

#[test]
fn policy_people_flags_parse_and_apply() {
    let f = policy_flags(&[
        "--name",
        "People",
        "--min-severity",
        "major",
        "--event",
        "fired",
        "--email-user",
        "ana",
        "--email-user",
        "ana",
        "--email-user",
        "bo@example.com",
        "--email-role",
        "operator",
        "--email-role",
        "workspace_admin",
        "--email-channel",
        "Ops mail",
    ]);
    assert_eq!(f.email_users, ["ana", "ana", "bo@example.com"]);
    assert_eq!(f.email_roles, [EmailRole::Operator, EmailRole::WorkspaceAdmin]);
    assert_eq!(f.email_channel.as_deref(), Some("Ops mail"));

    // No --channel is needed when people are emailed.
    let mut body = policy_body(None, &f, &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    let people = People { channel: Some("c9".into()), users: ids(&["u1", "u1", "u2"]) };
    apply_people(&mut body, &f, &people).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (body.email_channel.as_deref(), body.email_users.clone(), body.email_roles.clone()),
        (Some("c9"), ids(&["u1", "u2"]), vec![EmailRole::Operator, EmailRole::WorkspaceAdmin])
    );
    let json = serde_json::to_value(&body).unwrap_or_default();
    assert_eq!(json["email_roles"], json!(["operator", "workspace_admin"]));
    assert_eq!(json["channels"], json!([]));

    // People without an email channel are refused.
    let mut no_channel = body.clone();
    no_channel.email_channel = None;
    let only_users = policy_flags(&["--email-user", "u1"]);
    assert!(
        apply_people(&mut no_channel, &only_users, &People { channel: None, users: ids(&["u1"]) })
            .is_err_and(|e| e.message.contains("--email-channel"))
    );

    // --no-email-recipients clears them; the stored channels keep the policy whole.
    let mut stored = PolicyBody { email_channel: Some("c9".into()), email_users: ids(&["u1"]), ..stored_policy() };
    let all = vec!["policies", "update", "p1", "--no-email-recipients"];
    let AlertsCmd::Policies(PoliciesCmd::Update { flags, .. }) = parse(&all) else { panic!("update") };
    assert!(flags.any());
    apply_people(&mut stored, &flags, &People::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(stored, stored_policy());
    assert!(refused(&["policies", "update", "p1", "--no-email-recipients", "--email-role", "operator"]));
    assert!(refused(&["policies", "create", "--email-role", "boss"]));
}

#[test]
fn channel_commands_parse_their_flags() {
    let f = channel_flags(&["--name", "Ops webhook", "--kind", "webhook", "--url", "@url.txt", "--disabled"]);
    assert_eq!(
        (f.name.as_deref(), f.kind, f.url.as_deref()),
        (Some("Ops webhook"), Some(Kind::Webhook), Some("@url.txt"))
    );
    assert!(f.disabled && !f.enabled && f.secret_item.is_none());

    match parse(&["channels", "update", "ops", "--secret-item", "hmac-key", "--enabled", "--yes"]) {
        AlertsCmd::Channels(ChannelsCmd::Update { channel, flags, yes }) => {
            assert_eq!(
                (channel.as_str(), flags.secret_item.as_deref(), flags.enabled, yes),
                ("ops", Some("hmac-key"), true, true)
            );
        }
        other => panic!("{other:?}"),
    }

    assert!(matches!(parse(&["channels", "get", "ops"]), AlertsCmd::Channels(ChannelsCmd::Show { .. })));
    assert!(matches!(parse(&["channels", "test", "ops"]), AlertsCmd::Channels(ChannelsCmd::Test { .. })));
    assert!(matches!(
        parse(&["channels", "delete", "ops", "--yes"]),
        AlertsCmd::Channels(ChannelsCmd::Delete { yes: true, .. })
    ));
    assert!(refused(&["channels", "create", "--kind", "sms"]));
    assert!(refused(&["channels", "update", "ops", "--enabled", "--disabled"]));
    assert!(refused(&["channels", "update", "ops", "--secret-item", "x", "--no-secret-item"]));
}

#[test]
fn a_url_is_read_from_a_file_or_stdin_and_never_from_the_command_line() {
    assert_eq!(url_source("@-").ok(), Some(SecretSource::Stdin));
    assert_eq!(url_source("@hook.txt").ok(), Some(SecretSource::File(PathBuf::from("hook.txt"))));

    for literal in [URL, "@", ""] {
        let e = url_source(literal).err().map(|e| (e.exit, e.code, e.message));
        let Some((exit, code, message)) = e else { panic!("{literal} accepted") };
        assert_eq!((exit, code.as_str()), (Exit::Usage, "secret_on_command_line"));
        assert!(!message.contains("hooks.example.com"), "the refusal does not repeat the URL");
    }

    // Stdin: the trailing newline of `echo` goes.
    assert_eq!(read_secret(SecretFlag::Url, "@-", || Ok(format!("{URL}\r\n"))).ok().as_deref(), Some(URL));
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let file = dir.path().join("hook.txt");
    std::fs::write(&file, format!("  {URL}\n")).unwrap_or_else(|e| panic!("{e}"));
    let spec = format!("@{}", file.display());
    assert_eq!(
        read_secret(SecretFlag::Url, &spec, || panic!("stdin is not read for a file")).ok().as_deref(),
        Some(URL)
    );
    assert!(read_secret(SecretFlag::Url, "@-", || Ok("\n".into())).is_err_and(|e| e.exit == Exit::Usage));
    assert!(read_secret(SecretFlag::Url, "@-", || Ok(format!("{URL}\nsecond line\n"))).is_err());
    assert!(
        read_secret(SecretFlag::Url, "@no-such-file.txt", || Ok(String::new())).is_err_and(|e| e.exit == Exit::Usage)
    );
}

#[test]
fn a_new_channel_needs_name_kind_and_url() {
    let f = channel_flags(&["--name", "Ops webhook", "--kind", "webhook", "--url", "@u"]);
    let body = channel_body(None, &f, r(Some(URL), Some("item-1"))).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "name": "Ops webhook", "kind": "webhook", "enabled": true, "url": URL, "secret_item": "item-1" }))
    );
    assert!(!format!("{body:?}").contains("hooks.example.com"), "Debug hides the URL");
    let off = channel_flags(&["--name", "Chat", "--kind", "slack", "--url", "@u", "--disabled"]);
    let body = channel_body(None, &off, r(Some(URL), None)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "name": "Chat", "kind": "slack", "enabled": false, "url": URL }))
    );

    // Missing pieces, and a signed slack channel.
    assert!(channel_body(None, &f, r(None, None)).is_err_and(|e| e.exit == Exit::Usage));
    let no_kind = channel_flags(&["--name", "x", "--url", "@u"]);
    assert!(channel_body(None, &no_kind, r(Some(URL), None)).is_err());
    let signed = channel_flags(&["--name", "Chat", "--kind", "slack", "--url", "@u", "--secret-item", "k"]);
    assert!(
        channel_body(None, &signed, r(Some(URL), Some("k")))
            .is_err_and(|e| e.message.contains("leave out --secret-item"))
    );
}

#[test]
fn a_channel_update_changes_only_what_was_given() {
    let cur: ChannelBody = stored(
        "channel",
        &json!({
            "id": "c1", "workspace_id": "w1", "name": "Ops webhook", "kind": "webhook", "enabled": true,
            "target": "https://hooks.example.com", "secret_item": "item-1",
            "created_by": { "type": "user", "id": "u1" }, "created_at": 1, "updated_at": 2,
        }),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let update = |args: &[&str], url: Option<&str>, secret: Option<&str>| {
        let mut all = vec!["channels", "update", "ops"];
        all.extend_from_slice(args);
        let AlertsCmd::Channels(ChannelsCmd::Update { flags, .. }) = parse(&all) else { panic!("update") };
        channel_body(Some(cur.clone()), &flags, r(url, secret))
    };

    // Off: name, kind and secret stay; no URL is sent, so the stored one stays.
    let body = update(&["--disabled"], None, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "name": "Ops webhook", "kind": "webhook", "enabled": false, "secret_item": "item-1" }))
    );
    let body = update(&["--name", "Ops", "--url", "@u"], Some(URL), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((body.name.as_str(), body.url.as_deref(), body.enabled), ("Ops", Some(URL), true));
    let body = update(&["--no-secret-item"], None, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(body.secret_item, None);
    let body = update(&["--secret-item", "other"], None, Some("item-2")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(body.secret_item.as_deref(), Some("item-2"));

    // A signed channel cannot become a slack one without dropping the secret.
    assert!(update(&["--kind", "slack"], None, None).is_err_and(|e| e.message.contains("--no-secret-item")));
    assert!(update(&["--kind", "slack", "--no-secret-item"], None, None).is_ok());
    assert!(update(&[], None, None).is_err_and(|e| e.exit == Exit::Usage));

    // A kind this build does not know is an error, not a guess.
    let unknown = stored::<ChannelBody>("channel", &json!({ "name": "Pager", "kind": "sms" }));
    assert!(unknown.is_err_and(|e| e.code == "unknown_value"));
}

#[test]
fn an_email_channel_is_built_from_the_smtp_flags() {
    let f = channel_flags(&[
        "--name",
        "Ops mail",
        "--kind",
        "email",
        "--smtp-host",
        "smtp.example.com",
        "--smtp-user",
        "forge",
        "--smtp-password",
        "@pw.txt",
        "--from",
        "Forge <forge@example.com>",
        "--to",
        "ops@example.com",
        "--to",
        "oncall@example.com",
        "--to",
        "ops@example.com",
        "--subject-prefix",
        "[prod]",
    ]);
    let with_pw = Resolved { smtp_password: Some("Sm7p pw ".into()), ..Resolved::default() };
    let body = channel_body(None, &f, with_pw).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({
            "name": "Ops mail", "kind": "email", "enabled": true,
            "email": {
                "smtp_host": "smtp.example.com", "tls": "starttls", "username": "forge", "password": "Sm7p pw ",
                "from": "Forge <forge@example.com>", "to": ["ops@example.com", "oncall@example.com"],
                "subject_prefix": "[prod]",
            },
        }))
    );
    assert!(!format!("{body:?}").contains("Sm7p"), "Debug hides the password");

    // Missing SMTP pieces, a URL, a signature, SMTP flags on a webhook.
    let partial = channel_flags(&["--name", "m", "--kind", "email", "--smtp-host", "smtp.example.com"]);
    assert!(channel_body(None, &partial, r(None, None)).is_err_and(|e| e.message.contains("--from")));
    assert!(channel_body(None, &f, r(Some(URL), None)).is_err());
    let hook = channel_flags(&["--name", "h", "--kind", "webhook", "--url", "@u", "--to", "ops@example.com"]);
    assert!(channel_body(None, &hook, r(Some(URL), None)).is_err_and(|e| e.message.contains("--kind email")));

    // A user name never goes without TLS; a password needs a user name.
    let plain = channel_flags(&[
        "--name",
        "m",
        "--kind",
        "email",
        "--smtp-host",
        "h",
        "--from",
        "a@b.c",
        "--to",
        "d@e.f",
        "--tls",
        "none",
        "--smtp-user",
        "u",
    ]);
    assert!(channel_body(None, &plain, r(None, None)).is_err_and(|e| e.message.contains("without TLS")));
    let orphan = channel_flags(&[
        "--name",
        "m",
        "--kind",
        "email",
        "--smtp-host",
        "h",
        "--from",
        "a@b.c",
        "--to",
        "d@e.f",
        "--smtp-password",
        "@p",
    ]);
    let pw = Resolved { smtp_password: Some("x".into()), ..Resolved::default() };
    assert!(channel_body(None, &orphan, pw).is_err_and(|e| e.message.contains("--smtp-user")));

    // A password on the command line is refused like a URL.
    let e = secret_source(SecretFlag::SmtpPassword, "hunter2").err().map(|e| (e.code, e.message));
    let Some((code, message)) = e else { panic!("accepted") };
    assert_eq!(code, "secret_on_command_line");
    assert!(message.contains("--smtp-password") && !message.contains("hunter2"), "{message}");

    // A password keeps its spaces; only the line break goes.
    assert_eq!(read_secret(SecretFlag::SmtpPassword, "@-", || Ok(" p w \n".into())).ok().as_deref(), Some(" p w "));
}

#[test]
fn an_email_channel_update_changes_only_what_was_given() {
    let cur: ChannelBody = stored(
        "channel",
        &json!({
            "id": "c1", "name": "Ops mail", "kind": "email", "enabled": true, "target": "smtp://smtp.example.com:587",
            "email": {
                "smtp_host": "smtp.example.com", "smtp_port": 587, "tls": "starttls", "username": "forge",
                "password_set": true, "from": "forge@example.com", "to": ["ops@example.com"],
            },
        }),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let update = |args: &[&str], res: Resolved| {
        let mut all = vec!["channels", "update", "ops"];
        all.extend_from_slice(args);
        let AlertsCmd::Channels(ChannelsCmd::Update { flags, .. }) = parse(&all) else { panic!("update") };
        channel_body(Some(cur.clone()), &flags, res)
    };
    let body = update(&["--to", "a@example.com", "--to", "b@example.com"], Resolved::default())
        .unwrap_or_else(|e| panic!("{e}"));
    let e = body.email.unwrap_or_else(|| panic!("email"));
    assert_eq!((e.to.len(), e.username.as_deref(), e.password.as_deref()), (2, Some("forge"), None));
    assert_eq!(e.smtp_port, Some(587));

    // A new TLS mode takes its usual port unless one is given.
    let e = update(&["--tls", "tls"], Resolved::default()).unwrap_or_else(|e| panic!("{e}")).email;
    assert_eq!(e.map(|e| (e.tls, e.smtp_port)), Some((TlsMode::Tls, None)));
    let e = update(&["--no-smtp-user"], Resolved::default()).unwrap_or_else(|e| panic!("{e}")).email;
    assert_eq!(e.and_then(|e| e.username), None);
    let e = update(&["--subject-prefix", ""], Resolved::default()).unwrap_or_else(|e| panic!("{e}")).email;
    assert_eq!(e.and_then(|e| e.subject_prefix), None);

    // Away from email only with a URL.
    assert!(update(&["--kind", "webhook"], Resolved::default()).is_err());
    let to_hook = update(&["--kind", "webhook", "--url", "@u"], r(Some(URL), None)).unwrap_or_else(|e| panic!("{e}"));
    assert!(to_hook.email.is_none() && to_hook.url.is_some());
    assert!(refused(&["channels", "update", "ops", "--no-smtp-user", "--smtp-password", "@p"]));
}

#[test]
fn repeat_takes_durations_seconds_and_never() {
    assert_eq!(parse_repeat("never").ok(), Some(None));
    assert_eq!(parse_repeat("300").ok(), Some(Some(300)));
    assert_eq!(parse_repeat("5m").ok(), Some(Some(300)));
    assert_eq!(parse_repeat("4h").ok(), Some(Some(14_400)));
    assert_eq!(parse_repeat("1h30m").ok(), Some(Some(5400)));
    assert_eq!(parse_repeat("7d").ok(), Some(Some(604_800)));
    assert_eq!(parse_repeat("1w").ok(), Some(Some(604_800)));

    for bad in ["", "299", "4m", "8d", "604801", "soon", "1.5h", "-300", "99999999999999999999"] {
        assert!(parse_repeat(bad).is_err_and(|e| e.exit == Exit::Usage && e.message.contains("--repeat")), "{bad}");
    }
}

#[test]
fn policy_commands_parse_their_flags() {
    let f = policy_flags(&[
        "--name",
        "Critical to ops",
        "--min-severity",
        "critical",
        "--event",
        "fired",
        "--event",
        "resolved",
        "--channel",
        "ops",
        "--channel",
        "chat",
        "--rule",
        "r1",
        "--scope",
        "servers",
        "--scope-id",
        "web-01",
        "--repeat",
        "1h",
        "--disabled",
    ]);
    assert_eq!((f.name.as_deref(), f.min_severity), (Some("Critical to ops"), Some(Severity::Critical)));
    assert_eq!(f.events, [Event::Fired, Event::Resolved]);
    assert_eq!((f.channels.len(), f.rules.len(), f.scope, f.scope_ids.len()), (2, 1, Some(ScopeKind::Servers), 1));
    assert_eq!((f.repeat.as_deref(), f.disabled), (Some("1h"), true));
    assert!(matches!(
        parse(&["policies", "update", "p1", "--all-rules", "--scope", "all", "--yes"]),
        AlertsCmd::Policies(PoliciesCmd::Update { yes: true, .. })
    ));
    assert!(matches!(parse(&["policies", "get", "p1"]), AlertsCmd::Policies(PoliciesCmd::Show { .. })));
    assert!(refused(&["policies", "create", "--min-severity", "fatal"]));
    assert!(refused(&["policies", "create", "--event", "ended"]));
    assert!(refused(&["policies", "create", "--scope-id", "web-01"]), "--scope-id needs --scope");
    assert!(refused(&["policies", "update", "p1", "--rule", "r1", "--all-rules"]));
    assert!(refused(&["policies", "update", "p1", "--enabled", "--disabled"]));
}

#[test]
fn a_new_policy_is_built_from_the_flags() {
    let f = policy_flags(&[
        "--name",
        "Critical to ops",
        "--min-severity",
        "critical",
        "--event",
        "fired",
        "--event",
        "fired",
        "--channel",
        "ops",
        "--scope",
        "servers",
        "--scope-id",
        "web-01",
        "--repeat",
        "30m",
    ]);
    let body = policy_body(None, &f, &ids(&["c1", "c1"]), &ids(&["s1"])).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({
            "name": "Critical to ops", "enabled": true, "min_severity": "critical", "rules": [],
            "scope": { "kind": "servers", "ids": ["s1"] }, "events": ["fired"],
            "repeat_interval_secs": 1800, "channels": ["c1"],
        }))
    );

    // The smallest policy: no scope and no reminder fields at all.
    let f = policy_flags(&["--name", "All", "--min-severity", "info", "--event", "resolved", "--channel", "ops"]);
    let body = policy_body(None, &f, &ids(&["c1"]), &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({
            "name": "All", "enabled": true, "min_severity": "info", "rules": [],
            "events": ["resolved"], "channels": ["c1"],
        }))
    );

    // What a new policy needs, and what cannot be combined.
    for missing in [
        &["--min-severity", "info", "--event", "fired", "--channel", "c"][..],
        &["--name", "x", "--event", "fired", "--channel", "c"],
        &["--name", "x", "--min-severity", "info", "--channel", "c"],
        &["--name", "x", "--min-severity", "info", "--event", "fired"],
    ] {
        let f = policy_flags(missing);
        assert!(policy_body(None, &f, &f.channels, &[]).is_err_and(|e| e.message.contains("a new policy needs")));
    }

    let f = policy_flags(&[
        "--name",
        "x",
        "--min-severity",
        "info",
        "--event",
        "resolved",
        "--channel",
        "c",
        "--repeat",
        "1h",
    ]);
    assert!(policy_body(None, &f, &ids(&["c1"]), &[]).is_err_and(|e| e.message.contains("--event fired")));
    let f = policy_flags(&[
        "--name",
        "x",
        "--min-severity",
        "info",
        "--event",
        "fired",
        "--channel",
        "c",
        "--repeat",
        "1m",
    ]);
    assert!(policy_body(None, &f, &ids(&["c1"]), &[]).is_err_and(|e| e.message.contains("--repeat")));
    let f = policy_flags(&[
        "--name",
        "x",
        "--min-severity",
        "info",
        "--event",
        "fired",
        "--channel",
        "c",
        "--scope",
        "all",
        "--scope-id",
        "s",
    ]);
    assert!(policy_body(None, &f, &ids(&["c1"]), &ids(&["s"])).is_err_and(|e| e.message.contains("--scope all")));
}

#[test]
fn a_policy_update_changes_only_what_was_given() {
    let update = |args: &[&str], channels: &[&str], scope: &[&str]| {
        let mut all = vec!["policies", "update", "p1"];
        all.extend_from_slice(args);
        let AlertsCmd::Policies(PoliciesCmd::Update { flags, .. }) = parse(&all) else { panic!("update") };
        policy_body(Some(stored_policy()), &flags, &ids(channels), &ids(scope))
    };
    let ok = |args: &[&str], channels: &[&str], scope: &[&str]| {
        update(args, channels, scope).unwrap_or_else(|e| panic!("{e}"))
    };
    let b = ok(&["--disabled"], &[], &[]);
    assert_eq!(b, PolicyBody { enabled: false, ..stored_policy() }, "everything else stays");
    let b = ok(&["--min-severity", "warning", "--name", "Warnings"], &[], &[]);
    assert_eq!((b.min_severity, b.name.as_str(), b.channels.len()), (Severity::Warning, "Warnings", 2));

    // Lists are replaced as a whole.
    let b = ok(&["--channel", "chat"], &["c9"], &[]);
    assert_eq!((b.channels, b.rules, b.events.len()), (ids(&["c9"]), ids(&["r1"]), 2));
    let b = ok(&["--rule", "r7", "--rule", "r8"], &[], &[]);
    assert_eq!(b.rules, ids(&["r7", "r8"]));
    assert!(ok(&["--all-rules"], &[], &[]).rules.is_empty());

    // Scope: another kind, all of a kind, or none.
    assert_eq!(
        ok(&["--scope", "services", "--scope-id", "a1"], &[], &["a1"]).scope,
        Some(Scope::Services { ids: ids(&["a1"]) })
    );
    assert_eq!(ok(&["--scope", "servers"], &[], &[]).scope, Some(Scope::Servers { ids: Vec::new() }));
    assert_eq!(ok(&["--scope", "all"], &[], &[]).scope, None);

    // Reminders: changed, turned off, and tied to `fired`.
    assert_eq!(ok(&["--repeat", "600"], &[], &[]).repeat_interval_secs, Some(600));
    assert_eq!(ok(&["--repeat", "never"], &[], &[]).repeat_interval_secs, None);
    assert!(update(&["--event", "resolved"], &[], &[]).is_err_and(|e| e.message.contains("--repeat never")));
    let b = ok(&["--event", "resolved", "--repeat", "never"], &[], &[]);
    assert_eq!((b.events, b.repeat_interval_secs), (vec![Event::Resolved], None));
    assert!(update(&[], &[], &[]).is_err_and(|e| e.exit == Exit::Usage));
}

#[test]
fn a_stored_policy_reads_back_as_a_body() {
    let p = json!({
        "id": "p1", "workspace_id": "w1", "name": "Critical to ops", "enabled": true,
        "min_severity": "critical", "rules": ["r1"], "scope": { "kind": "servers", "ids": ["s1"] },
        "events": ["fired", "resolved"], "repeat_interval_secs": 3600, "channels": ["c1", "c2"],
        "created_by": { "type": "user", "id": "u1" }, "created_at": 1, "updated_at": 2,
    });
    assert_eq!(stored::<PolicyBody>("policy", &p).ok(), Some(stored_policy()));

    // `scope` and `repeat_interval_secs` are left out when unset.
    let bare =
        json!({ "name": "All", "enabled": false, "min_severity": "info", "events": ["fired"], "channels": ["c1"] });
    let b = stored::<PolicyBody>("policy", &bare).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((b.scope, b.repeat_interval_secs, b.rules.len(), b.enabled), (None, None, 0, false));
}

#[test]
fn delivery_commands_parse_their_flags() {
    match parse(&["deliveries", "list", "--alarm", "a1", "--channel", "ops", "--status", "failed", "--limit", "20"]) {
        AlertsCmd::Deliveries(DeliveriesCmd::List { alarm, channel, status, workspace, paging }) => {
            assert_eq!((alarm.as_deref(), channel.as_deref(), status), (Some("a1"), Some("ops"), Some(Status::Failed)));
            assert_eq!((workspace, paging.p.limit), (None, 20));
        }
        other => panic!("{other:?}"),
    }

    assert!(matches!(parse(&["deliveries", "show", "d1"]), AlertsCmd::Deliveries(DeliveriesCmd::Show { .. })));
    assert!(refused(&["deliveries", "list", "--status", "lost"]));

    for s in [Status::Pending, Status::Sending, Status::Sent, Status::Failed, Status::Cancelled, Status::Suppressed] {
        assert_eq!(s.to_possible_value().map(|v| v.get_name().to_owned()).as_deref(), Some(s.as_str()));
    }

    assert_eq!(with_workspace(CHANNELS, Some("w 1")), "/api/v1/notification-channels?workspace=w+1");
}

#[test]
fn a_test_that_was_not_sent_fails_the_command() {
    let sent = json!({ "id": "d1", "status": "sent", "last_http_status": 204 });
    assert!(test_outcome("ops", &sent).is_ok());
    let failed = json!({ "id": "d2", "status": "failed", "last_http_status": 500, "last_error": "http_status" });
    let e = test_outcome("ops", &failed).err().map(|e| (e.exit, e.code, e.message));
    let Some((exit, code, message)) = e else { panic!("a failed test passed") };
    assert_eq!((exit, code.as_str()), (Exit::JobFailed, "delivery_failed"));
    assert!(message.contains("status failed, HTTP 500, error http_status"), "{message}");
    assert!(message.contains("deliveries show d2"), "{message}");
    let blocked = json!({ "id": "d3", "status": "failed", "last_error": "blocked_target" });
    assert!(test_outcome("ops", &blocked).is_err_and(|e| e.message.contains("status failed, error blocked_target")));
}

#[test]
fn views_name_channels_and_list_attempts() {
    let channels = json!([{ "id": "c1", "name": "Ops webhook" }]);
    let row = policy_row(&json!({ "id": "p1", "channels": ["c1", "gone"] }), &channels);
    assert_eq!(row["channel_names"], "Ops webhook, gone");
    let view = json!({
        "id": "d1", "status": "failed", "channel_name": "Ops webhook",
        "attempts": [
            { "delivery_id": "d1", "number": 1, "at": 0, "ok": false, "http_status": 503, "error": "http_status", "duration_ms": 12 },
            { "delivery_id": "d1", "number": 2, "at": 0, "ok": false, "error": "timeout", "duration_ms": 15000 },
        ],
    });
    let text = delivery_text(&view);
    assert!(text.contains("channel_name  Ops webhook"), "{text}");
    assert!(text.contains("attempts:\n  NUMBER  AT  OK  HTTP  ERROR        DURATION (MS)\n"), "{text}");
    assert!(text.contains("  1       0   no  503   http_status  12\n"), "{text}");
    assert!(text.contains("  2       0   no  -     timeout      15000\n"), "{text}");

    // No attempts yet: no empty table.
    assert!(!delivery_text(&json!({ "id": "d2", "status": "pending", "attempts": [] })).contains("attempts"));
}

#[test]
fn viewer_is_an_alias_of_the_customer_email_role() {
    let f = policy_flags(&["--name", "Read-only", "--email-role", "viewer", "--email-channel", "Ops mail"]);
    assert_eq!(f.email_roles, [EmailRole::Customer]);
    assert_eq!(serde_json::to_value(EmailRole::Customer).ok(), Some(serde_json::json!("customer")));
}
