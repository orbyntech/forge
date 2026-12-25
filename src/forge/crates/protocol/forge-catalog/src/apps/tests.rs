use super::*;

/// Review of #68: `PASS` inside a word (BYPASS, COMPASS) is no secret.
#[test]
fn secret_names_follow_one_rule() {
    for k in ["DB_PASSWORD", "smtp_passwd", "GPG_PASSPHRASE", "API_KEY", "JWT_SECRET", "GH_TOKEN", "PASS", "REDIS_PASS"]
    {
        assert!(looks_secret_env(k), "{k}");
    }

    for k in ["BYPASS_CACHE", "COMPASS_URL", "MODE", "PASSENGER_COUNT"] {
        assert!(!looks_secret_env(k), "{k}");
    }
}

#[test]
fn log_file_patterns_are_checked() {
    assert!(valid_log_file_pattern("/srv/forge/apps/prod/api/logs/*.log"));
    assert!(valid_log_file_pattern("/data/app/app-?.log"));
    assert!(!valid_log_file_pattern("logs/*.log"), "relative");
    assert!(!valid_log_file_pattern("/srv/*/logs/a.log"), "a wildcard folder");
    assert!(!valid_log_file_pattern("/srv/forge/../etc/shadow"));
    assert!(!valid_log_file_pattern("/srv/logs/"));
}

/// D-186: only real `.service` units outside Forge's own can be adopted.
#[test]
fn adoptable_units() {
    assert!(valid_adoptable_unit("postgresql.service"));
    assert!(valid_adoptable_unit("postgresql@16-main.service"));
    assert!(!valid_adoptable_unit("forge-app-prod-web.service"));
    assert!(!valid_adoptable_unit("postgresql"));
    assert!(!valid_adoptable_unit("a b.service"));
    assert!(!valid_adoptable_unit("../x.service"));

    // Review of #68: units that keep the node reachable are refused.
    for u in [
        "sshd.service",
        "ssh.service",
        "docker.service",
        "containerd.service",
        "systemd-networkd.service",
        "getty@tty1.service",
        "dbus.service",
    ] {
        assert!(!valid_adoptable_unit(u), "{u}");
    }

    assert!(valid_adoptable_unit("dockerd-exporter.service"), "only exact names and prefixes");
}

#[test]
fn instance_states_use_the_runtimes_own_words() {
    assert_eq!(Runtime::Container.instance_state("active"), "running");
    assert_eq!(Runtime::Container.instance_state("inactive"), "exited");
    assert_eq!(Runtime::Container.instance_state("running"), "running");
    assert_eq!(Runtime::Container.instance_state("exited"), "exited");
    assert_eq!(Runtime::Container.instance_state("not-deployed"), "not-deployed");
    assert_eq!(Runtime::Systemd.instance_state("running"), "active");
    assert_eq!(Runtime::Systemd.instance_state("active"), "active");
    assert_eq!(Runtime::Systemd.instance_state("failed"), "failed");
    assert_eq!(Runtime::parse("container"), Some(Runtime::Container));
    assert_eq!(Runtime::parse("vm"), None);
}

#[test]
fn the_older_restart_flag_still_decides_without_a_policy() {
    let mut s = svc();
    assert_eq!(s.effective_restart(), RestartPolicy::UnlessStopped);
    s.restart = false;
    assert_eq!(s.effective_restart(), RestartPolicy::No);
    s.restart_policy = Some(RestartPolicy::OnFailure);
    s.restart_max_attempts = 4;
    assert!(s.validate().is_ok());

    let unit = s.service_unit("staging-api");
    assert!(unit.contains("Restart=on-failure"), "{unit}");
    assert!(unit.contains("StartLimitBurst=5"), "{unit}");
}

#[test]
fn a_spec_without_options_serializes_as_before() {
    // Older agents refuse unknown fields: nothing new may appear.
    let v = serde_json::to_value(svc()).unwrap();

    for k in ["restart_policy", "restart_max_attempts", "cap_add", "ulimits", "tmpfs", "dns", "init", "networks"] {
        assert!(v.get(k).is_none(), "{k} leaked into an old-style spec");
    }

    assert!(!svc().options().needs_new_agent());
}

#[test]
fn container_options_are_refused_on_native_services() {
    let mut s = svc();
    s.init = true;
    assert!(s.validate().unwrap_err().contains("containers only"));
}

fn svc() -> AppSpec {
    AppSpec {
        environment: "staging".into(),
        name: "api".into(),
        runtime: Runtime::Systemd,
        command: "/srv/forge/apps/staging/api/venv/bin/gunicorn app:app -b 127.0.0.1:8000".into(),
        working_dir: String::new(),
        image: String::new(),
        ports: vec![],
        volumes: vec![],
        env: vec![("DATABASE_URL".into(), "postgres://u:p@db/x".into()), ("WORKERS".into(), "4".into())],
        env_files: vec!["postgresql".into()],
        restart: true,
        dependencies: vec![],
        cpu_millis: 0,
        memory_mb: 0,
        entrypoint: String::new(),
        user: String::new(),
        hostname: String::new(),
        labels: vec![],
        extra_hosts: vec![],
        healthcheck: None,
        listen_port: None,
        health: None,
        stop_timeout_secs: 0,
        read_only: false,
        slot: String::new(),
        release: String::new(),
        artifact: None,
        swarm: None,
        mesh_network: None,
        restart_policy: None,
        restart_max_attempts: 0,
        cap_add: vec![],
        cap_drop: vec![],
        ulimits: vec![],
        tmpfs: vec![],
        dns: vec![],
        sysctls: vec![],
        devices: vec![],
        init: false,
        networks: vec![],
        files: vec![],
        adopted_container: String::new(),
        adopted_unit: String::new(),
        log_files: vec![],
        log_max_mb: 0,
    }
}

#[test]
fn debug_output_hides_environment_values() {
    let mut s = svc();
    s.env = vec![("DATABASE_PASSWORD".into(), "hunter2-very-secret".into()), ("PORT".into(), "8080".into())];
    let d = format!("{s:?}");
    assert!(!d.contains("hunter2-very-secret") && !d.contains("8080"), "{d}");
    assert!(d.contains("DATABASE_PASSWORD=***") && d.contains("PORT=***"), "{d}");
}

#[test]
fn app_users_are_readable_and_fit_linux() {
    let s = svc();
    assert_eq!(s.user_candidates()[0], "staging-api", "readable first");
    assert_eq!(s.user_mark(), "Orbyn Forge app staging/api");
    assert_eq!(s.legacy_user(), format!("fa-api-{}", short_hash("staging-api")));
    let mut long = svc();
    long.environment = "production-europe-west".into();
    long.name = "billing-reconciliation-worker".into();
    let c = long.user_candidates();
    assert_eq!(c.len(), 1, "too long for the readable form: {c:?}");

    for s in [&svc(), &long] {
        for u in s.user_candidates() {
            assert!(u.len() <= APP_USER_MAX, "{u}");
            assert!(u.as_bytes()[0].is_ascii_lowercase() && !u.ends_with('-'), "{u}");
            assert!(u.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{u}");
        }
    }

    assert!(c[0].starts_with("production-europe-west-bi-") && c[0].len() == APP_USER_MAX, "{c:?}");

    // The fallback differs from the readable name and is stable.
    let fb = &svc().user_candidates()[1];
    assert!(fb.starts_with("staging-api-") && fb.len() == "staging-api-".len() + 6, "{fb}");
    assert_eq!(&svc().user_candidates()[1], fb);
}

#[test]
fn service_spec_renders_unit_env_and_launcher() {
    let s = svc();
    s.validate().unwrap();
    let unit = s.service_unit("staging-api");
    assert!(unit.contains("EnvironmentFile=-/etc/forge/pkgs/postgresql.env"));
    assert!(unit.contains("EnvironmentFile=/etc/forge/apps/staging/api.env"));
    let log = unit.find("Environment=FORGE_LOG_URL=http://127.0.0.1:5341").unwrap();
    assert!(unit.contains("Environment=OTEL_EXPORTER_OTLP_LOGS_ENDPOINT=http://127.0.0.1:5341/v1/logs\n"), "{unit}");
    assert!(unit.contains("Environment=OTEL_EXPORTER_OTLP_LOGS_PROTOCOL=http/protobuf\n"), "{unit}");
    assert!(log < unit.find("EnvironmentFile=/etc").unwrap(), "the app's own value wins");
    assert!(unit.contains("User=staging-api\nGroup=staging-api\n"));
    assert!(unit.contains("Restart=always"));
    assert_eq!(s.env_file().lines().nth(1), Some("DATABASE_URL=postgres://u:p@db/x"));
    assert!(s.launcher_script().ends_with("-b 127.0.0.1:8000\n"));
}

#[test]
fn rejects_injection_and_bad_input() {
    let mut s = svc();
    s.env.push(("BAD".into(), "a\nExecStartPre=/bin/evil".into()));
    assert!(s.validate().is_err(), "newline in value");
    let mut s = svc();
    s.env.push(("1BAD".into(), "x".into()));
    assert!(s.validate().is_err());
    let mut s = svc();
    s.command = "run\nmore".into();
    assert!(s.validate().is_err());
    let mut s = svc();
    s.name = "../etc".into();
    assert!(s.validate().is_err());
    let mut s = svc();
    s.env_files = vec!["nope".into()];
    assert!(s.validate().is_err());
}

#[test]
fn container_and_job_specs() {
    let mut c = svc();
    c.runtime = Runtime::Container;
    c.command = String::new();
    c.image = "ghcr.io/org/api:1.4".into();
    c.ports = vec!["8080:80".into(), "127.0.0.1:9000:9000/tcp".into()];
    c.volumes = vec!["/srv/forge/apps/staging/api/data:/data".into()];
    c.validate().unwrap();
    c.ports = vec!["80".into()];
    assert!(c.validate().is_err());
    c.ports = vec![];
    c.volumes = vec!["/../x:/data".into()];
    assert!(c.validate().is_err());

    // Host takeover through volumes is refused (security regression).
    for v in [
        "/:/host",
        "/var/run/docker.sock:/s",
        "/run/docker.sock:/s",
        "/var/lib/forge-agent:/a",
        "/etc:/e:ro",
        "/opt/forge/stacks/a/b:/x",
        "/var/lib/docker/volumes:/v",
        "//etc/./ssh:/x",
    ] {
        c.volumes = vec![v.into()];
        assert!(c.validate().is_err(), "{v}");
    }

    c.volumes = vec!["/srv/data/api:/data".into()];
    c.validate().unwrap();

    // A read-only folder inside /etc (certificates) passes validation; it
    // is privileged at deploy. Writable, credentials and /etc itself do not.
    c.volumes = vec!["/etc/letsencrypt:/etc/letsencrypt:ro".into()];
    c.validate().unwrap();

    for v in ["/etc/letsencrypt:/c", "/etc/ssh:/s:ro", "/etc/shadow:/s:ro", "/etc/forge/x:/f:ro", "/etc/:/e:ro"] {
        c.volumes = vec![v.into()];
        let e = c.validate().unwrap_err();
        assert!(e.contains("not allowed"), "{v}: {e}");
    }

    c.volumes = vec!["/etc/letsencrypt:/c".into()];
    assert!(c.validate().unwrap_err().contains("read-only"), "the refusal says what to change");
    c.volumes = vec!["/srv/data/api:/data".into()];

    // Named Docker volumes: a safe name and an absolute target.
    c.volumes = vec!["pgdata:/var/lib/postgresql/data".into(), "cache_1:/cache:ro".into()];
    c.validate().unwrap();
    assert_eq!(volume_host_path("pgdata:/data"), None);
    assert_eq!(volume_host_path("/srv/x:/data"), Some("/srv/x"));

    for v in ["../etc:/x", "pg data:/x", "pgdata:relative", "-flag:/x", "pgdata", "a:/b:rx"] {
        c.volumes = vec![v.into()];
        assert!(c.validate().is_err(), "{v}");
    }
}

#[test]
fn a_listening_port_is_for_native_services_only() {
    let spec = |v: serde_json::Value| -> AppSpec { serde_json::from_value(v).unwrap() };
    let mut s = spec(serde_json::json!({
        "environment": "pay", "name": "api", "runtime": "systemd", "command": "python3 app.py", "listen_port": 8080
    }));
    s.validate().unwrap();
    assert_eq!(serde_json::to_value(&s).unwrap()["listen_port"], 8080);
    s.listen_port = Some(0);
    assert!(s.validate().is_err(), "port 0");
    s.listen_port = None;
    assert!(serde_json::to_value(&s).unwrap().get("listen_port").is_none(), "omitted when unset");
    let ctr = spec(serde_json::json!({
        "environment": "pay", "name": "web", "runtime": "container", "image": "nginx:1", "listen_port": 80
    }));
    assert!(ctr.validate().unwrap_err().contains("containers publish ports"));
}
#[test]
fn dependencies_and_container_options_are_validated() {
    let base = || -> AppSpec {
        serde_json::from_value(serde_json::json!({
            "environment": "pay", "name": "api", "runtime": "systemd", "command": "python3 app.py"
        }))
        .unwrap()
    };
    let mut s = base();
    s.dependencies =
        vec![Dependency { package: "python".into(), version: "system".into(), params: Default::default() }];
    s.validate().unwrap();
    s.dependencies.push(s.dependencies[0].clone());
    assert!(s.validate().is_err(), "duplicate runtime");
    s.dependencies = vec![Dependency { package: "redis".into(), version: "distro".into(), params: Default::default() }];
    assert!(s.validate().is_err(), "not a runtime");
    s.dependencies = vec![Dependency {
        package: "dotnet".into(),
        version: "8.0".into(),
        params: [("flavor".to_owned(), "sdk".to_owned())].into(),
    }];
    s.validate().unwrap();

    let mut s = base();
    s.healthcheck = Some(HealthCheck {
        command: "true".into(),
        interval_secs: 30,
        timeout_secs: 5,
        retries: 3,
        start_period_secs: 0,
        start_interval_secs: 0,
    });
    assert!(s.validate().is_err(), "health check is for containers");

    let mut c: AppSpec = serde_json::from_value(serde_json::json!({
        "environment": "shop", "name": "web", "runtime": "container", "image": "nginx:alpine",
        "cpu_millis": 500, "memory_mb": 256, "user": "101:101", "hostname": "web",
        "labels": [["team", "shop"]], "extra_hosts": ["db:10.64.1.5"],
        "healthcheck": {"command": "wget -qO- localhost"}
    }))
    .unwrap();
    c.validate().unwrap();
    c.labels = vec![("forge.app".into(), "x".into())];
    assert!(c.validate().is_err(), "reserved label");
    c.labels.clear();
    c.extra_hosts = vec!["db:not-an-ip".into()];
    assert!(c.validate().is_err());
    c.extra_hosts = vec!["db:host-gateway".into()];
    c.validate().unwrap();
    c.extra_hosts.clear();
}

#[test]
fn launcher_puts_runtimes_on_path() {
    let mut s: AppSpec = serde_json::from_value(serde_json::json!({
        "environment": "pay", "name": "api", "runtime": "systemd", "command": "dotnet Api.dll",
        "dependencies": [
            {"package": "dotnet", "version": "8.0", "params": {"flavor": "aspnetcore"}},
            {"package": "php", "version": "8.3"}
        ]
    }))
    .unwrap();
    s.validate().unwrap();
    let l = s.launcher_script();
    assert!(l.contains("DOTNET_ROOT=/opt/forge/pkgs/dotnet/8.0"));
    assert!(l.contains("PATH=\"/srv/forge/apps/pay/api/.forge/bin:$PATH\""));
    assert!(l.trim_end().ends_with("exec dotnet Api.dll"));
    assert_eq!(s.runtime_links(), vec![("php".to_owned(), "/usr/bin/php8.3".to_owned())]);
    s.dependencies.clear();
    assert_eq!(s.launcher_script().lines().count(), 3, "no runtime lines without dependencies");
}

/// A host port the agent holds (its log listener on 5341, the syslog and
/// GELF receivers) is refused with a message that names it; other ports,
/// another protocol and the container side are fine.
#[test]
fn reserved_host_ports_are_refused() {
    let ctr = |ports: &[&str]| -> AppSpec {
        serde_json::from_value(serde_json::json!({
            "environment": "ops", "name": "seq", "runtime": "container", "image": "datalust/seq:2024", "ports": ports
        }))
        .unwrap()
    };

    for ports in [&["5341:80"][..], &["127.0.0.1:5341:80"], &["8080:80", "5514:514/udp"], &["12201:12201/tcp"]] {
        let s = ctr(ports);
        s.validate().unwrap();
        assert!(s.check_reserved_ports().is_err(), "{ports:?}");
    }

    let e = ctr(&["5341:80"]).check_reserved_ports().unwrap_err().to_string();
    assert!(e.starts_with("host port 5341/tcp is reserved by the Forge agent's log listener"), "{e}");
    assert!(e.ends_with("publish another host port such as 5380"), "{e}");

    for ports in [&["5380:80"][..], &["5341:5341/udp"], &["5380:5341"]] {
        ctr(ports).check_reserved_ports().unwrap();
    }

    let native: AppSpec = serde_json::from_value(serde_json::json!({
        "environment": "ops", "name": "api", "runtime": "systemd", "command": "./api", "listen_port": 5341
    }))
    .unwrap();
    let e = native.check_reserved_ports().unwrap_err().to_string();
    assert!(e.contains("listen on another port"), "{e}");
}
