use serde_json::json;

use super::*;
use crate::error::{CliError, Exit, Result};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

fn no_stdin() -> Result<String> {
    Err(CliError::usage("stdin must not be read"))
}

/// Found on the lab: `--env` stored `DB_PASSWORD` plain where the console
/// would seal it, and turned an existing secret into a plain variable.
#[test]
fn env_flags_follow_the_console_secret_rule() {
    let flags = AppFlags { env: s(&["DB_PASSWORD=x", "MODE=prod", "SESSION=y"]), ..AppFlags::default() };
    let mut body = json!({ "env": [{ "key": "SESSION", "secret": true }] });
    let changes = Changes { flags: &flags, secrets: vec![], unset_env: &[] };
    apply(&mut body, changes).unwrap_or_default();

    assert_eq!(
        body["env"],
        json!([
            { "key": "SESSION", "value": "y", "secret": true },
            { "key": "DB_PASSWORD", "value": "x", "secret": true },
            { "key": "MODE", "value": "prod" },
        ])
    );
}

#[test]
fn a_container_is_created_from_flags_alone() {
    let flags = AppFlags {
        runtime: Some(Runtime::Container),
        image: Some("nginx:1.27".into()),
        ports: s(&["8080:80"]),
        env: s(&["MODE=prod", "URL=https://x/?a=b"]),
        volumes: s(&["/srv/forge/apps/shop-prod/web/html:/usr/share/nginx/html:ro"]),
        restart: Some(false),
        ..AppFlags::default()
    };
    let changes = Changes { flags: &flags, secrets: vec![("TOKEN".into(), "s3cr3t".into())], unset_env: &[] };
    let body = create_body(None, Some("ns-1".into()), Some("web"), changes).unwrap_or_default();
    assert_eq!(
        body,
        json!({
            "environment_id": "ns-1", "name": "web", "runtime": "container", "image": "nginx:1.27",
            "ports": ["8080:80"], "restart": false, "restart_policy": "no",
            "volumes": ["/srv/forge/apps/shop-prod/web/html:/usr/share/nginx/html:ro"],
            "env": [
                { "key": "MODE", "value": "prod" },
                { "key": "URL", "value": "https://x/?a=b" },
                { "key": "TOKEN", "value": "s3cr3t", "secret": true },
            ],
        })
    );
}

#[test]
fn flags_change_a_file_and_required_fields_are_named() {
    let file = json!({ "environment_id": "ns-1", "name": "api", "runtime": "systemd", "command": "old",
                       "env": [{ "key": "A", "value": "1" }] });
    let flags = AppFlags { command: Some("new".into()), listen_port: Some(8080), ..AppFlags::default() };
    let body = create_body(Some(file), None, None, Changes::of(&flags)).unwrap_or_default();
    assert_eq!(
        (&body["command"], &body["listen_port"], &body["env"][0]["key"]),
        (&json!("new"), &json!(8080), &json!("A"))
    );
    let none = AppFlags::default();
    let e = create_body(None, Some("ns".into()), Some("x"), Changes::of(&none));
    assert!(e.as_ref().is_err_and(|e| e.exit == Exit::Usage && e.message.contains("--runtime")), "{e:?}");
    let e = create_body(None, None, Some("x"), Changes::of(&none));
    assert!(e.is_err_and(|e| e.message.contains("--environment")));
}

#[test]
fn an_update_starts_from_the_stored_definition() {
    let stored = json!({
        "id": "a1", "name": "web", "runtime": "container", "environment_id": "ns-1",
        "spec": { "environment": "shop-prod", "image": "nginx:1.26", "ports": ["8080:80"], "listen_port": null,
                  "restart": true, "health": { "checks": [] }, "command": "" },
        "env": [{ "key": "MODE", "value": "prod", "secret": false }, { "key": "TOKEN", "value": null, "secret": true },
                { "key": "OLD", "value": "x", "secret": false }],
    });
    let mut body = definition(&stored);

    // The server's own fields and the health policy are not sent back.
    assert!(body.get("environment").is_none() && body.get("health").is_none() && body.get("listen_port").is_none());
    let flags = AppFlags { image: Some("nginx:1.27".into()), env: s(&["MODE=uat"]), ..AppFlags::default() };
    let unset = s(&["OLD"]);
    assert!(apply(&mut body, Changes { flags: &flags, secrets: Vec::new(), unset_env: &unset }).is_ok());
    assert_eq!(body["image"], "nginx:1.27");
    assert_eq!(body["ports"], json!(["8080:80"]), "lists that were not given stay");
    assert_eq!(
        body["env"],
        json!([{ "key": "MODE", "value": "uat" }, { "key": "TOKEN", "secret": true }]),
        "MODE replaced, the stored secret kept (no value sent), OLD dropped"
    );
    let missing = s(&["NOPE"]);
    let e = apply(&mut body, Changes { flags: &AppFlags::default(), secrets: Vec::new(), unset_env: &missing });
    assert!(e.is_err_and(|e| e.exit == Exit::Usage));
}

#[test]
fn console_flags_set_change_and_remove_the_link() {
    let mut body = json!({ "runtime": "container", "image": "minio:1" });
    let set = AppFlags { console_port: Some(9001), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&set)).is_ok());
    assert_eq!(body["console"], json!({ "port": 9001 }));

    let change = AppFlags {
        console_path: Some("/admin".into()),
        console_scheme: Some(ConsoleScheme::Https),
        ..AppFlags::default()
    };
    assert!(apply(&mut body, Changes::of(&change)).is_ok());
    assert_eq!(body["console"], json!({ "port": 9001, "path": "/admin", "scheme": "https" }));

    let clear = AppFlags { console_port: Some(0), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&clear)).is_ok());
    assert!(body.get("console").is_none());

    let no_port = AppFlags { console_path: Some("/x".into()), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&no_port)).is_err_and(|e| e.exit == Exit::Usage));
    let bad_path = AppFlags { console_port: Some(80), console_path: Some("x".into()), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&bad_path)).is_err_and(|e| e.message.contains("start with")));
}

#[test]
fn container_option_flags_map_onto_the_definition() {
    let flags = AppFlags {
        restart_policy: Some(RestartPolicy::OnFailure),
        restart_max_attempts: Some(3),
        cap_drop: s(&["ALL"]),
        dns: s(&["192.0.2.53"]),
        tmpfs: s(&["/tmp:64", "/run"]),
        init: Some(true),
        networks: s(&["backend"]),
        ..AppFlags::default()
    };
    let mut body = definition(&json!({ "runtime": "container", "version": 7, "spec": {}, "env": [] }));
    assert!(apply(&mut body, Changes::of(&flags)).is_ok());

    assert_eq!(body["version"], 7, "the loaded version goes back for the 409 check");
    assert_eq!((&body["restart_policy"], &body["restart"]), (&json!("on-failure"), &json!(true)));
    assert_eq!(body["restart_max_attempts"], 3);
    assert_eq!(body["tmpfs"], json!([{ "target": "/tmp", "size_mb": 64 }, { "target": "/run", "size_mb": 0 }]));
    assert_eq!((&body["init"], &body["networks"]), (&json!(true), &json!(["backend"])));
    assert!(parse_tmpfs("/tmp:big").is_err());
}

#[test]
fn init_alone_means_true() {
    #[derive(clap::Parser)]
    struct Wrap {
        #[command(flatten)]
        flags: AppFlags,
    }

    let parse = |args: &[&str]| <Wrap as clap::Parser>::try_parse_from(args).map(|w| w.flags.init);
    assert_eq!(parse(&["t", "--init"]).ok(), Some(Some(true)));
    assert_eq!(parse(&["t", "--init", "false"]).ok(), Some(Some(false)));
    assert_eq!(parse(&["t"]).ok(), Some(None));
}

#[test]
fn secret_and_config_flags_send_vault_item_names_only() {
    let flags = AppFlags {
        secrets: s(&["db password", "api-token:token"]),
        configs: s(&["nginx conf:/etc/nginx/nginx.conf"]),
        ..AppFlags::default()
    };
    let mut body = definition(&json!({ "runtime": "container", "spec": {}, "env": [] }));
    assert!(apply(&mut body, Changes::of(&flags)).is_err(), "`db password` makes no valid default path");

    let flags = AppFlags {
        secrets: s(&["db password:db", "api-token"]),
        configs: s(&["nginx conf:/etc/nginx/nginx.conf"]),
        ..AppFlags::default()
    };
    assert!(apply(&mut body, Changes::of(&flags)).is_ok());
    let files = &body["secret_files"];
    assert_eq!(files[0], json!({ "kind": "secret", "item": "db password", "target": "/run/secrets/db" }));
    assert_eq!(files[1]["target"], "/run/secrets/api-token");
    assert_eq!(files[2], json!({ "kind": "config", "item": "nginx conf", "target": "/etc/nginx/nginx.conf" }));

    let bad = AppFlags { configs: s(&[":/etc/x"]), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&bad)).is_err());
}

#[test]
fn restart_flags_override_a_stored_policy() {
    let stored = json!({ "runtime": "systemd", "spec": { "restart": true, "restart_policy": "on-failure",
                         "restart_max_attempts": 3 }, "env": [] });

    // `--restart false` must stop restarts, not leave the stored policy in charge.
    let mut body = definition(&stored);
    let off = AppFlags { restart: Some(false), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&off)).is_ok());
    assert_eq!((&body["restart_policy"], &body["restart"]), (&json!("no"), &json!(false)));
    assert!(body.get("restart_max_attempts").is_none(), "attempts dropped with on-failure");

    // Another policy drops the stored attempts the server would refuse.
    let mut body = definition(&stored);
    let always = AppFlags { restart_policy: Some(RestartPolicy::Always), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&always)).is_ok());
    assert_eq!(body["restart_policy"], "always");
    assert!(body.get("restart_max_attempts").is_none());

    // A count asked for under another policy is an error, not dropped silently.
    let mut body = definition(&json!({ "runtime": "systemd", "spec": { "restart": true }, "env": [] }));
    let attempts = AppFlags { restart_max_attempts: Some(3), ..AppFlags::default() };
    let e = apply(&mut body, Changes::of(&attempts));
    assert!(e.is_err_and(|e| e.exit == Exit::Usage && e.message.contains("--restart-policy on-failure")));

    // Unrelated flags keep a stored on-failure count.
    let mut body = definition(&stored);
    let image = AppFlags { command: Some("/usr/bin/true".into()), ..AppFlags::default() };
    assert!(apply(&mut body, Changes::of(&image)).is_ok());
    assert_eq!(body["restart_max_attempts"], 3);
}

#[test]
fn env_pairs_are_checked() {
    assert_eq!(
        parse_env(&s(&["A=", "B=x=y"])).ok(),
        Some(vec![("A".into(), String::new()), ("B".into(), "x=y".into())])
    );

    for bad in ["A", "=x", "1A=x", "A B=x"] {
        assert!(parse_env(&s(&[bad])).is_err(), "{bad}");
    }
}

#[test]
fn secrets_never_come_from_the_command_line() {
    let e = parse_secret_env(&s(&["TOKEN=hunter2"]));
    assert!(
        e.is_err_and(|e| e.exit == Exit::Usage && e.code == "secret_on_command_line" && !e.message.contains("hunter2"))
    );
    assert_eq!(
        parse_secret_env(&s(&["A", "B=@b.txt", "C=@-"])).ok(),
        Some(vec![
            ("A".into(), SecretSource::Stdin),
            ("B".into(), SecretSource::File("b.txt".into())),
            ("C".into(), SecretSource::Stdin),
        ])
    );
    assert!(parse_secret_env(&s(&["bad key"])).is_err());
}

#[test]
fn secret_values_are_read_from_stdin_or_files() {
    // One key: all of stdin, without the trailing newline.
    let one = vec![("TOKEN".to_owned(), SecretSource::Stdin)];
    assert_eq!(
        read_secrets(&one, || Ok("p=ss word\r\n".into())).ok(),
        Some(vec![("TOKEN".into(), "p=ss word".into())])
    );

    // Several: one KEY=VALUE line each.
    let two = vec![("A".to_owned(), SecretSource::Stdin), ("B".to_owned(), SecretSource::Stdin)];
    assert_eq!(
        read_secrets(&two, || Ok("B=2=2\nA=1\n".into())).ok(),
        Some(vec![("A".into(), "1".into()), ("B".into(), "2=2".into())])
    );
    assert!(read_secrets(&two, || Ok("A=1\n".into())).is_err_and(|e| e.message.contains("`B=<value>`")));
    assert!(read_secrets(&one, || Ok("\n".into())).is_err(), "an empty secret is refused");

    // A piped `KEY=value` line for that one key: the value only.
    assert_eq!(
        read_secrets(&one, || Ok("TOKEN=flk_abc\r\n\r\n".into())).ok(),
        Some(vec![("TOKEN".into(), "flk_abc".into())])
    );
    assert_eq!(
        read_secrets(&one, || Ok("TOKENX=1\n".into())).ok(),
        Some(vec![("TOKEN".into(), "TOKENX=1".into())]),
        "another name is part of the value"
    );

    // A file: stdin is not touched.
    let dir = tempfile::tempdir().ok();
    let path = dir.as_ref().map(|d| d.path().join("token")).unwrap_or_default();
    assert!(std::fs::write(&path, "from-file\n").is_ok());
    let file = vec![("TOKEN".to_owned(), SecretSource::File(path))];
    assert_eq!(read_secrets(&file, no_stdin).ok(), Some(vec![("TOKEN".into(), "from-file".into())]));
    let gone = vec![("TOKEN".to_owned(), SecretSource::File("does/not/exist".into()))];
    assert!(read_secrets(&gone, no_stdin).is_err_and(|e| e.exit == Exit::Usage));
}

#[test]
fn placements_take_a_role_per_node() {
    assert_eq!(parse_placement("lab-b", Role::Active).ok(), Some(("lab-b".into(), Role::Active)));
    assert_eq!(parse_placement("lab-c:standby", Role::Active).ok(), Some(("lab-c".into(), Role::Standby)));
    assert_eq!(parse_placement("lab-c:active", Role::Standby).ok(), Some(("lab-c".into(), Role::Active)));
    assert_eq!(parse_placement("lab-c", Role::Standby).ok(), Some(("lab-c".into(), Role::Standby)));
    assert!(parse_placement("lab-c:primary", Role::Active).is_err_and(|e| e.exit == Exit::Usage));
    assert!(parse_placement(":standby", Role::Active).is_err());
    assert_eq!(
        placement_body(&[("s1".into(), Role::Active), ("s2".into(), Role::Standby)]),
        json!([{ "server_id": "s1", "role": "active" }, { "server_id": "s2", "role": "standby" }])
    );
}

/// `services update <id> --collect-logs false` was refused as if no field
/// was given: [`AppFlags::any`] must count every flag, and a `false` too.
#[test]
fn every_definition_flag_alone_counts_as_a_change() {
    use clap::{Args as _, FromArgMatches as _};

    let cmd = AppFlags::augment_args(clap::Command::new("flags").no_binary_name(true));
    let longs: Vec<(String, Vec<String>)> = cmd
        .get_arguments()
        .filter_map(|a| {
            let values = a.get_possible_values().iter().map(|v| v.get_name().to_owned()).collect();
            Some((a.get_long()?.to_owned(), values))
        })
        .collect();
    assert!(longs.iter().any(|(l, v)| l == "collect-logs" && v.contains(&"false".to_owned())), "{longs:?}");

    for (long, values) in longs {
        let values = if values.is_empty() { s(&["1"]) } else { values };

        for value in values {
            let given = [format!("--{long}"), value];
            let flags = cmd.clone().try_get_matches_from(&given).and_then(|m| AppFlags::from_arg_matches(&m));
            assert!(flags.is_ok_and(|f| f.any()), "{given:?} is not counted as a change");
        }
    }
}

#[test]
fn a_false_flag_turns_the_stored_setting_off() {
    let mut body = json!({ "init": true, "inject_log_key": true, "collect_logs": true, "restart": true });
    let flags = AppFlags {
        init: Some(false),
        inject_log_key: Some(false),
        collect_logs: Some(false),
        restart: Some(false),
        ..AppFlags::default()
    };
    assert!(apply(&mut body, Changes::of(&flags)).is_ok());

    for key in ["init", "inject_log_key", "collect_logs", "restart"] {
        assert_eq!(body[key], json!(false), "{key}");
    }
}

/// What `forge -o json services show` prints works as a `--file`.
#[test]
fn a_shown_service_is_accepted_as_a_file() {
    let shown = json!({
        "schema": "forge.cli/v1",
        "result": {
            "id": "s-1", "name": "web", "environment_id": "ns-1", "runtime": "container", "version": 7,
            "spec": { "image": "nginx:1.27", "stop_timeout_secs": 15, "environment": "prod", "command": null },
            "env": [{ "key": "MODE", "value": "prod", "secret": false }],
        },
    });
    let flags = AppFlags { stop_timeout: Some(30), ..AppFlags::default() };
    let body = create_body(Some(from_file(shown.clone())), None, None, Changes::of(&flags)).unwrap_or_default();
    assert_eq!(
        body,
        json!({
            "environment_id": "ns-1", "name": "web", "runtime": "container", "image": "nginx:1.27",
            "stop_timeout_secs": 30, "env": [{ "key": "MODE", "value": "prod" }],
        })
    );

    let bare = from_file(shown["result"].clone());
    assert_eq!(bare["image"], "nginx:1.27", "without the CLI's envelope too");
    let flat = json!({ "name": "web", "image": "nginx:1.27" });
    assert_eq!(from_file(flat.clone()), flat, "a flat definition is not touched");
}

#[test]
fn a_shown_service_names_the_secrets_it_lacks() {
    let shown = json!({
        "name": "web", "environment_id": "ns-1", "runtime": "container", "spec": { "image": "nginx:1.27" },
        "env": [{ "key": "API_TOKEN", "secret": true }],
    });
    let flags = AppFlags::default();
    let e = create_body(Some(from_file(shown.clone())), None, None, Changes::of(&flags));
    assert!(e.is_err_and(|e| e.to_string().contains("API_TOKEN")));

    let given = Changes { flags: &flags, secrets: vec![("API_TOKEN".into(), "x".into())], unset_env: &[] };
    assert!(create_body(Some(from_file(shown)), None, None, given).is_ok());
}
