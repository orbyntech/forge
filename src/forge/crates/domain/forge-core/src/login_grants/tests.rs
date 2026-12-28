use super::*;

fn grant(accounts: &[&str]) -> LoginGrant {
    LoginGrant {
        id: LoginGrantId::new(),
        grantee: Grantee::User(UserId::new()),
        scope: EntityRef::new(EntityKind::Server, ServerId::new()),
        accounts: accounts.iter().map(|a| (*a).to_owned()).collect(),
        any_account: false,
        default_account: None,
        commands: vec![],
        ssh_tunnel: false,
        expires_at: None,
        created_by: "test".into(),
        created_at: Timestamp(0),
    }
}

fn node() -> NodeAccounts {
    NodeAccounts {
        logins: ["root", "dev", "ops", "builder"].map(str::to_owned).to_vec(),
        privileged: Some(vec![
            PrivilegedAccount { name: "ops".into(), why: vec!["sudo".into()] },
            PrivilegedAccount { name: "builder".into(), why: vec!["docker".into()] },
        ]),
    }
}

#[test]
fn a_named_account_is_granted_and_no_other() {
    let g = [grant(&["dev", "root"])];
    assert!(decide(&g, &node(), "dev", LoginUse::Shell).is_ok());
    assert!(decide(&g, &node(), "root", LoginUse::Shell).is_ok(), "named, so allowed");
    assert_eq!(decide(&g, &node(), "ops", LoginUse::Shell), Err(LoginRefusal::AccountNotGranted));
    assert_eq!(decide(&[], &node(), "dev", LoginUse::Undecided), Err(LoginRefusal::AccountNotGranted));
}

#[test]
fn a_wildcard_never_covers_root_or_what_equals_root() {
    let g = [LoginGrant { any_account: true, ..grant(&[]) }];
    assert!(decide(&g, &node(), "dev", LoginUse::Shell).is_ok());

    for a in ["root", "ops", "builder"] {
        assert_eq!(decide(&g, &node(), a, LoginUse::Shell), Err(LoginRefusal::PrivilegedAccount), "{a}");
    }

    // A system account with a shell, or one from a directory service.
    assert_eq!(decide(&g, &node(), "postgres", LoginUse::Shell), Err(LoginRefusal::AccountUnknown));

    // An older agent does not say which accounts are privileged.
    let silent = NodeAccounts { privileged: None, ..node() };
    assert_eq!(decide(&g, &silent, "dev", LoginUse::Shell), Err(LoginRefusal::AccountUnknown));
    assert_eq!(accounts(&g, &node()), ["dev"]);
    assert!(accounts(&g, &silent).is_empty());
}

#[test]
fn listed_commands_allow_those_and_nothing_else() {
    let g = [LoginGrant { commands: vec!["systemctl status shop".into()], ..grant(&["ci"]) }];
    assert!(decide(&g, &node(), "ci", LoginUse::Command("systemctl status shop")).is_ok());
    assert!(decide(&g, &node(), "ci", LoginUse::Undecided).is_ok());

    for c in ["systemctl status shop ", "systemctl status shop; id", "systemctl stop shop", ""] {
        let got = decide(&g, &node(), "ci", LoginUse::Command(c));
        assert_eq!(got, Err(LoginRefusal::CommandNotListed), "{c:?}");
    }

    assert_eq!(decide(&g, &node(), "ci", LoginUse::Shell), Err(LoginRefusal::NoShell));
    assert_eq!(decide(&g, &node(), "ci", LoginUse::SshTunnel), Err(LoginRefusal::NoSshTunnel));
}

#[test]
fn the_default_is_the_closest_one_that_works() {
    let far = LoginGrant { default_account: Some("root".into()), ..grant(&["root"]) };
    let near = LoginGrant { default_account: Some("dev".into()), ..grant(&["dev"]) };
    assert_eq!(default_account(&[near, far.clone()], &node()).as_deref(), Some("dev"));

    // A default that a wildcard does not cover here is passed over.
    let any = LoginGrant { any_account: true, default_account: Some("ops".into()), ..grant(&[]) };
    assert_eq!(default_account(&[any, far], &node()).as_deref(), Some("root"));
    assert_eq!(default_account(&[grant(&["dev"])], &node()).as_deref(), Some("dev"), "the only one");
    assert_eq!(default_account(&[grant(&["dev", "ci"])], &node()), None);
}

#[test]
fn a_grant_is_checked_before_it_is_saved() {
    assert!(grant(&["dev"]).check().is_ok());
    assert!(LoginGrant { ssh_tunnel: true, ..grant(&[]) }.check().is_ok());

    let bad = [
        grant(&[]),
        grant(&["-oProxyCommand"]),
        LoginGrant { default_account: Some("root".into()), ..grant(&["dev"]) },
        LoginGrant { commands: vec![" ".into()], ..grant(&["dev"]) },
        LoginGrant { ssh_tunnel: true, commands: vec!["id".into()], ..grant(&["dev"]) },
        LoginGrant { scope: EntityRef::platform(), ..grant(&["dev"]) },
    ];

    for g in bad {
        assert!(g.check().is_err(), "{g:?}");
    }
}

#[test]
fn only_an_update_reports_without_refusing() {
    assert_eq!(GrantMode::from_setting(Some("report")), GrantMode::Report);
    assert_eq!(GrantMode::from_setting(Some("enforce")), GrantMode::Enforce);
    assert_eq!(GrantMode::from_setting(None), GrantMode::Enforce);

    for r in LoginRefusal::ALL {
        assert_eq!(LoginRefusal::parse(r.as_str()), Some(r));
    }
}
