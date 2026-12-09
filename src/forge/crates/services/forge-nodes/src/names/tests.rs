//! Labels, rows, lists and the sync schedule.

use forge_catalog::names::check_label;
use forge_core::model::NodeRole;
use forge_core::{EnvironmentId, Timestamp};

use super::*;

fn server(host: &str, display: Option<&str>, created: i64, cluster: Option<ClusterId>) -> Server {
    Server {
        id: ServerId::new(),
        workspace_id: WorkspaceId::new(),
        environment_id: None::<EnvironmentId>,
        cluster_id: cluster,
        role: NodeRole::Worker,
        display_name: display.map(str::to_owned),
        hostname: host.into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(created),
    }
}

#[test]
fn labels_prefer_what_users_set_and_never_collide() {
    let a = server("web.example.com", None, 1, None);
    let b = server("WEB", None, 2, None);
    let c = server("db", Some("Primary DB"), 3, None);
    let d = server("x", None, 4, None);
    let e = server("!!!", None, 5, None);
    let set = HashMap::from([(d.id, ("web".to_owned(), true))]);
    let l = node_labels(&[&a, &b, &c, &d, &e], &set);
    assert_eq!(l[&d.id], NodeLabel { label: "web".into(), explicit: true }, "set labels win");
    assert!(
        l[&a.id].label.starts_with("web-") && l[&b.id].label.starts_with("web-") && l[&a.id].label != l[&b.id].label
    );
    assert_eq!(l[&c.id].label, "primary-db", "from the console name");
    assert!(l[&e.id].label.starts_with("node-"));
    assert!(l.values().all(|x| check_label(&x.label).is_ok()));

    // A bad stored label is ignored rather than written.
    let l = node_labels(&[&a], &HashMap::from([(a.id, ("Bad Label".to_owned(), true))]));
    assert_eq!(l[&a.id].label, "web");
}

/// Review of D-084: stored labels never move. Renaming node a away from
/// `web-1` leaves b's `-<id>` label alone, and `web-1` stays free.
#[test]
fn labels_are_sticky_and_freed_names_stay_free() {
    let a = server("web-1", None, 1, None);
    let b = server("web-1", None, 2, None);
    let first = node_labels(&[&a, &b], &HashMap::new());
    assert_eq!(first[&a.id].label, "web-1");
    let b_label = first[&b.id].label.clone();
    assert!(b_label.starts_with("web-1-"));

    // Both are stored after the first pass; a is renamed by a user.
    let mut stored: StoredLabels = first.iter().map(|(id, l)| (*id, (l.label.clone(), false))).collect();
    stored.insert(a.id, ("front".into(), true));
    let after = node_labels(&[&a, &b], &stored);
    assert_eq!(after[&b.id].label, b_label, "b keeps its label");
    assert!(after.values().all(|l| l.label != "web-1"), "web-1 stays free");

    // A console rename does not move a stored label either.
    let mut renamed = b.clone();
    renamed.display_name = Some("Totally New".into());
    assert_eq!(node_labels(&[&a, &renamed], &stored)[&b.id].label, b_label);

    // A new node never takes a stored label.
    let c = server("front", None, 3, None);
    assert_ne!(node_labels(&[&a, &b, &c], &stored)[&c.id].label, "front");
}

#[test]
fn each_node_gets_mesh_addresses_only_inside_its_fabric() {
    let c = ClusterId::new();
    let (a, b, x) = (server("a", None, 1, Some(c)), server("b", None, 2, Some(c)), server("x", None, 3, None));
    let row = |s: &Server, name: &str, addr: &str, mesh: Option<[u8; 4]>| NameRow {
        name: name.into(),
        kind: "node",
        server_id: s.id,
        node: s.hostname.clone(),
        cluster_id: s.cluster_id,
        address: Some(addr.parse().unwrap()),
        mesh_address: mesh.map(Ipv4Addr::from),
        app: None,
        ports: vec![],
        srv: None,
    };
    let fleet = Fleet {
        suffix: "local".into(),
        servers: vec![],
        labels: HashMap::new(),
        clusters: HashMap::new(),
        subnets: HashMap::new(),
        rows: vec![
            row(&a, "a.lab.local", "192.168.1.10", Some([10, 64, 0, 1])),
            row(&b, "b.lab.local", "192.168.1.11", Some([10, 64, 0, 2])),
            row(&x, "x.local", "127.0.0.1", None),
        ],
    };
    let for_a = fleet.entries_for(&a);
    assert!(for_a.contains(&NameEntry { name: "b.lab.local".into(), ip: "10.64.0.2".parse().unwrap() }));
    assert!(!for_a.iter().any(|e| e.name == "x.local"), "a loopback address is useless to other nodes");
    let for_x = fleet.entries_for(&x);
    assert!(for_x.contains(&NameEntry { name: "b.lab.local".into(), ip: "192.168.1.11".parse().unwrap() }));
    assert!(for_x.contains(&NameEntry { name: "x.local".into(), ip: "127.0.0.1".parse().unwrap() }), "itself");
    let names = |e: Vec<NameEntry>| NodeNames { entries: e, ..NodeNames::default() };
    assert_eq!(hash(&names(for_a)), hash(&names(fleet.entries_for(&a))), "stable");
}

#[test]
fn sends_are_due_on_change_reconnect_and_after_the_resend_gap() {
    let id = ServerId::new();
    let mut s = Sync::default();
    let list = Arc::new(NodeNames::default());
    s.desired.insert(id, (7, list.clone()));
    assert!(due_now(&mut s, id, 0).is_some());
    assert!(due_now(&mut s, id, 0).is_none(), "in flight");
    s.inflight.clear();
    s.sent.insert(id, (7, 0));
    assert!(due_now(&mut s, id, 1_000).is_none(), "in sync");
    let gap = i64::try_from(RESEND.as_millis()).unwrap();
    assert!(due_now(&mut s, id, gap).is_some(), "resent after the gap");
    s.inflight.clear();
    s.desired.insert(id, (8, list));
    assert!(due_now(&mut s, id, gap + 1).is_some(), "changed");
    s.inflight.clear();
    s.failed.insert(id, (1, gap + 60_000, "x".into()));
    assert!(due_now(&mut s, id, gap + 2).is_none(), "backing off");
}

/// A pass spreads its sends over the change gap: every delay is below
/// it, so a node is sent a changed list within the same gap as before.
#[test]
fn pass_sends_are_spread_within_the_change_gap() {
    let gap_ns = u64::try_from(CHANGE_GAP.as_nanos()).unwrap();

    assert_eq!(within(CHANGE_GAP, 0), Duration::ZERO);
    assert_eq!(within(CHANGE_GAP, gap_ns - 1), CHANGE_GAP - Duration::from_nanos(1));
    assert_eq!(within(CHANGE_GAP, gap_ns), Duration::ZERO);
    assert_eq!(within(Duration::ZERO, 12_345), Duration::ZERO);

    let by_draw: HashSet<Duration> = (0..1_000).map(|r| within(CHANGE_GAP, r * 9_999_999)).collect();

    assert_eq!(by_draw.len(), 1_000, "different draws give different delays");

    let delays: HashSet<Duration> = (0..100).map(|_| within(CHANGE_GAP, random_draw())).collect();

    assert!(delays.iter().all(|d| *d < CHANGE_GAP));
    assert!(delays.len() > 90, "each send draws its own delay: {}", delays.len());
}

/// The repair resend comes 10 to 12 minutes after the last send, drawn
/// per send, and `due_now` waits for that node's own time.
#[test]
fn repair_resends_are_spread_per_node() {
    let resend = i64::try_from(RESEND.as_millis()).unwrap();

    assert_eq!(resend_after_ms(0), resend);
    assert!(resend_after_ms(u64::MAX) < resend + resend / 5 + 1);

    let draws: HashSet<i64> = (0..100).map(|_| resend_after_ms(random_draw())).collect();

    assert!(draws.iter().all(|d| (resend..=resend + resend / 5).contains(d)));
    assert!(draws.len() > 1, "nodes sent together get different resend times");

    let (a, b) = (ServerId::new(), ServerId::new());
    let mut s = Sync::default();
    let list = Arc::new(NodeNames::default());

    for id in [a, b] {
        s.desired.insert(id, (7, list.clone()));
        s.sent.insert(id, (7, 0));
    }

    s.resend_after.insert(a, resend + 30_000);
    s.resend_after.insert(b, resend + 90_000);

    assert!(due_now(&mut s, a, resend).is_none(), "a waits past the base interval");
    assert!(due_now(&mut s, a, resend + 30_000).is_some());
    assert!(due_now(&mut s, b, resend + 30_000).is_none(), "b is not resent with a");
    assert!(due_now(&mut s, b, resend + 90_000).is_some());
}

/// The shared lists are exactly what `entries_for` gives each node.
#[test]
fn shared_lists_equal_per_node_lists() {
    let (c1, c2) = (ClusterId::new(), ClusterId::new());
    let servers = vec![
        server("a", None, 1, Some(c1)),
        server("b", None, 2, Some(c1)),
        server("c", None, 3, Some(c2)),
        server("d", None, 4, None),
        server("e", None, 5, None),
        server("lo", None, 6, None),
    ];
    let rows = servers
        .iter()
        .enumerate()
        .map(|(i, s)| NameRow {
            name: format!("{}.local", s.hostname),
            kind: "node",
            server_id: s.id,
            node: s.hostname.clone(),
            cluster_id: s.cluster_id,
            address: Some(if s.hostname == "lo" {
                "127.0.0.1".parse().unwrap()
            } else {
                format!("192.168.1.{}", i + 10).parse().unwrap()
            }),
            mesh_address: s.cluster_id.map(|_| Ipv4Addr::new(10, 64, 0, u8::try_from(i + 1).unwrap())),
            app: None,
            ports: vec![],
            srv: None,
        })
        .collect();
    let fleet = Fleet {
        suffix: "local".into(),
        servers: servers.clone(),
        labels: HashMap::new(),
        rows,
        clusters: HashMap::new(),
        subnets: HashMap::new(),
    };
    let lists = fleet.lists();

    for s in &servers {
        let own = fleet.entries_for(s);
        assert_eq!(lists[&s.id].1.entries, own, "{}", s.hostname);
        assert_eq!(lists[&s.id].0, hash(&NodeNames { entries: own, ..NodeNames::default() }));
    }

    assert!(Arc::ptr_eq(&lists[&servers[0].id].1, &lists[&servers[1].id].1), "same fabric shares one list");
    assert!(Arc::ptr_eq(&lists[&servers[3].id].1, &lists[&servers[4].id].1), "no fabric shares one list");
    assert!(!Arc::ptr_eq(&lists[&servers[3].id].1, &lists[&servers[5].id].1), "a loopback node gets its own");
}

/// Two nodes share one list, serialised once, but each gets a command
/// signed for it alone: the other node refuses it.
#[test]
fn a_shared_list_is_still_signed_for_one_node() {
    let servers = vec![server("a", None, 1, None), server("b", None, 2, None)];
    let rows = servers
        .iter()
        .enumerate()
        .map(|(i, s)| NameRow {
            name: format!("{}.local", s.hostname),
            kind: "node",
            server_id: s.id,
            node: s.hostname.clone(),
            cluster_id: None,
            address: Some(format!("192.0.2.{}", i + 10).parse().unwrap()),
            mesh_address: None,
            app: None,
            ports: vec![],
            srv: None,
        })
        .collect();
    let fleet = Fleet {
        suffix: "local".into(),
        servers: servers.clone(),
        labels: HashMap::new(),
        rows,
        clusters: HashMap::new(),
        subnets: HashMap::new(),
    };
    let lists = fleet.lists();
    let (a, b) = (servers[0].id, servers[1].id);
    let shared = &lists[&a].1;

    assert!(Arc::ptr_eq(shared, &lists[&b].1));
    assert_eq!(shared.entries_json.as_deref(), Some(serde_json::to_string(&shared.entries).unwrap().as_str()));

    let ctx = || NamesContext { suffix: "local".into(), containers: false, upstream_forge_dns: vec![], now_ms: 0 };
    let cmd = host_names_command(shared, ctx()).unwrap();
    let signer = forge_proto::CommandSigner::generate().unwrap();
    let now = Timestamp(1_764_115_200_000);
    let (_, for_a) = signer.issue(&a.to_string(), SYSTEM_PRINCIPAL, cmd, now, Duration::from_secs(120));
    let (_, for_b) = signer.issue(
        &b.to_string(),
        SYSTEM_PRINCIPAL,
        host_names_command(shared, ctx()).unwrap(),
        now,
        Duration::from_secs(120),
    );
    let verifier = |id: ServerId| forge_proto::CommandVerifier::new(signer.public_key(), id.to_string(), Timestamp(0));

    assert_eq!(verifier(b).verify(&for_a, now), Err(forge_proto::VerifyError::WrongTarget));
    assert_eq!(verifier(a).verify(&for_b, now), Err(forge_proto::VerifyError::WrongTarget));

    let body = verifier(a).verify(&for_a, now).unwrap();
    let Some(Command::HostNames(h)) = body.command else { panic!("not a names command") };
    assert_eq!(h.entries_json, *shared.entries_json.as_deref().unwrap());
    assert!(verifier(b).verify(&for_b, now).is_ok());
}

#[test]
fn a_changed_list_waits_for_the_change_gap() {
    let id = ServerId::new();
    let mut s = Sync::default();
    s.desired.insert(id, (2, Arc::new(NodeNames::default())));
    s.sent.insert(id, (1, 0));
    let gap = i64::try_from(CHANGE_GAP.as_millis()).unwrap();
    assert!(due_now(&mut s, id, gap - 1).is_none(), "sent a moment ago");
    assert!(due_now(&mut s, id, gap).is_some(), "after the gap");

    // A first send never waits.
    let new = ServerId::new();
    s.desired.insert(new, (2, Arc::new(NodeNames::default())));
    assert!(due_now(&mut s, new, 0).is_some());
}

fn state_row(service: &str, n: u32, ip: &str, health: &str, state: &str) -> (ServerId, StateRow) {
    let row = StateRow {
        service: service.into(),
        number: Some(n),
        state: state.into(),
        health: Some(health.into()),
        mesh_ip: Some(ip.parse().unwrap()),
    };

    (ServerId::new(), row)
}

#[test]
fn stack_rows_name_healthy_replicas_and_every_running_one() {
    let st = StackNames {
        workspace_id: WorkspaceId::new(),
        environment_id: forge_core::EnvironmentId::new(),
        stack: "orders".into(),
        ports: HashMap::from([("api".to_owned(), (8080, "tcp".to_owned()))]),
        rows: vec![
            state_row("api", 1, "10.64.10.2", "healthy", "running"),
            state_row("api", 2, "10.64.12.4", "", "running"),
            state_row("api", 3, "10.64.12.5", "unhealthy", "running"),
            state_row("api", 4, "10.64.12.6", "", "exited"),
            state_row("redis", 1, "10.64.12.7", "", "running"),
        ],
    };
    let c = ClusterId::new();
    let labels = StackLabels { environment: "prod", cluster: Some(c) };
    let name = |l: &[&str], _: Option<ClusterId>| Some(format!("{}.c1.local", l.join(".")));
    let rows = stack_rows(&st, &labels, &|_| "lab-b".into(), &name);
    let svc: Vec<_> = rows.iter().filter(|r| r.kind == KIND_STACK_SERVICE).collect();
    let reps: Vec<&str> = rows.iter().filter(|r| r.kind == KIND_REPLICA).map(|r| r.name.as_str()).collect();

    assert_eq!(svc.len(), 2, "two healthy or unchecked replicas");
    assert!(svc.iter().all(|r| r.name == "api.orders.prod.c1.local" && r.address.is_none()));
    assert_eq!(svc[0].srv.as_ref().unwrap().port, 8080);
    assert_eq!(reps, vec!["api-1.orders.prod.c1.local", "api-2.orders.prod.c1.local", "api-3.orders.prod.c1.local"]);
    assert!(!rows.iter().any(|r| r.name.starts_with("redis")), "no port, no name");
}

#[test]
fn a_replica_name_loses_to_a_service_name() {
    let mk = |name: &str, kind: &'static str| NameRow {
        name: name.into(),
        kind,
        server_id: ServerId::new(),
        node: String::new(),
        cluster_id: None,
        address: None,
        mesh_address: None,
        app: None,
        ports: vec![],
        srv: None,
    };
    let mut rows = vec![
        mk("api-2.orders.prod.local", KIND_STACK_SERVICE),
        mk("api-2.orders.prod.local", KIND_REPLICA),
        mk("api-1.orders.prod.local", KIND_REPLICA),
    ];
    resolve_clashes(&mut rows);

    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.kind != KIND_REPLICA || r.name == "api-1.orders.prod.local"));
}
