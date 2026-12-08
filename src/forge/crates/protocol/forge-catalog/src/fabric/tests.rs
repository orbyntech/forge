//! Tests of the fabric address plan and mesh planner.

use std::net::Ipv4Addr;

use super::*;

/// Security review: `status` on any interface (`server.manage` only)
/// showed remote-access devices' keys and home endpoints.
#[test]
fn fabric_ops_touch_only_forge_interfaces() {
    let op = |iface: &str| FabricOp::Status { iface: iface.into() }.validate();
    assert!(op(&interface_name("01a1d3c6-2bb3")).is_ok());

    for other in ["fgacc01a1d3", "wg0", "eth0", "tailscale0"] {
        assert!(op(other).is_err(), "{other}");
        assert!(FabricOp::Remove { iface: other.into() }.validate().is_err(), "{other}");
    }
}

#[test]
fn network_ops_validate_bounds() {
    let iface = interface_name("a1b2c3d4");
    let ensure = |subnet: &str, mtu: u16| {
        FabricOp::NetworkEnsure { iface: iface.clone(), subnet: subnet.parse().unwrap(), mtu }.validate()
    };

    assert!(ensure("10.64.12.0/24", MESH_MTU).is_ok());
    assert!(ensure("10.64.0.0/20", 1280).is_ok());
    assert!(ensure("10.64.12.0/28", 1500).is_ok());
    assert!(ensure("10.64.0.0/19", MESH_MTU).is_err());
    assert!(ensure("10.64.12.0/29", MESH_MTU).is_err());
    assert!(ensure("10.64.12.0/24", 1279).is_err());
    assert!(ensure("10.64.12.0/24", 1501).is_err());
    assert!(
        FabricOp::NetworkEnsure { iface: "eth0".into(), subnet: "10.64.12.0/24".parse().unwrap(), mtu: MESH_MTU }
            .validate()
            .is_err()
    );
    assert!(FabricOp::NetworkRemove { iface: "wg0".into() }.validate().is_err());
    assert_eq!(network_name(&iface), "forge-forgea1b2c3");
    assert_eq!(network_bridge(&iface), "fgforgea1b");
}

fn spec(s: &str) -> FabricSpec {
    FabricSpec {
        subnet: s.parse().unwrap(),
        mode: FabricMode::Mesh,
        domain: "lab.forge.internal".into(),
        port: 51820,
        endpoints: Default::default(),
    }
}
fn ids(n: usize, p: &str) -> Vec<String> {
    (0..n).map(|i| format!("{p}{i}")).collect()
}

#[test]
fn cidr_parses_normalises_and_overlaps() {
    let c: Cidr = "10.42.7.9/24".parse().unwrap();
    assert_eq!(c.to_string(), "10.42.7.0/24");
    assert!(c.overlaps(&"10.42.0.0/16".parse().unwrap()));
    assert!(!c.overlaps(&"10.42.8.0/24".parse().unwrap()));
    assert!("10.42.7.0".parse::<Cidr>().is_err());
    assert!("10.42.7.0/33".parse::<Cidr>().is_err());
}

#[test]
fn spec_validation() {
    assert!(spec("10.64.0.0/16").validate().is_ok());
    assert!(spec("10.64.0.0/8").validate().is_err());
    assert!(spec("8.8.0.0/16").validate().is_err());
    let mut s = spec("10.64.0.0/16");
    s.domain = "bad domain".into();
    assert!(s.validate().is_err());
    let mut s = spec("10.64.0.0/16");
    s.mode = FabricMode::Routed;
    assert!(s.validate().unwrap_err().contains("routed mode is not supported"));
}

#[test]
fn large_layout_allocates_nodes_blocks_and_services() {
    let s = spec("10.64.0.0/16");
    let out = allocate(&s, &ids(2, "n"), &ids(1, "svc"), &[], &[]).unwrap();
    let get = |k, o: &str| out.iter().find(|l| l.kind == k && l.owner == o).unwrap().cidr.to_string();
    assert_eq!(get(LeaseKind::Node, "n0"), "10.64.0.16/32");
    assert_eq!(get(LeaseKind::Node, "n1"), "10.64.0.17/32");
    assert_eq!(get(LeaseKind::Block, "n0"), "10.64.10.0/24");
    assert_eq!(get(LeaseKind::Block, "n1"), "10.64.11.0/24");
    assert_eq!(get(LeaseKind::Service, "svc0"), "10.64.1.0/32");
}

#[test]
fn small_layout_and_capacity() {
    let s = spec("10.64.5.0/24");
    let out = allocate(&s, &ids(1, "n"), &ids(1, "s"), &[], &[]).unwrap();
    assert!(out.iter().any(|l| l.kind == LeaseKind::Block && l.cidr.to_string() == "10.64.5.96/28"));
    assert!(out.iter().any(|l| l.kind == LeaseKind::Service && l.cidr.to_string() == "10.64.5.32/32"));
    assert_eq!(s.layout().max_nodes(), 10);
    assert!(allocate(&s, &ids(11, "n"), &[], &[], &[]).is_err());
}

#[test]
fn allocation_is_stable_and_respects_pins() {
    let s = spec("10.64.0.0/16");
    let first = allocate(&s, &ids(3, "n"), &[], &[], &[]).unwrap();

    // n0 leaves: n1/n2 keep their addresses, a new node takes the freed slot.
    let again = allocate(&s, &["n1".into(), "n2".into(), "n9".into()], &[], &first, &[]).unwrap();
    let addr = |v: &[Lease], o: &str| v.iter().find(|l| l.kind == LeaseKind::Node && l.owner == o).unwrap().cidr;
    assert_eq!(addr(&first, "n1"), addr(&again, "n1"));
    assert_eq!(addr(&again, "n9").to_string(), "10.64.0.16/32");

    // A pin wins over a previous lease and is kept.
    let pin =
        Lease { kind: LeaseKind::Node, owner: "n1".into(), cidr: "10.64.0.100/32".parse().unwrap(), pinned: false };
    let pinned = allocate(&s, &["n1".into()], &[], &first, &[pin]).unwrap();
    assert_eq!(addr(&pinned, "n1").to_string(), "10.64.0.100/32");
    assert!(pinned.iter().any(|l| l.pinned));

    // Pins outside their range, or twice the same address, are refused.
    let bad = Lease { kind: LeaseKind::Node, owner: "n1".into(), cidr: "10.64.1.5/32".parse().unwrap(), pinned: true };
    assert!(allocate(&s, &["n1".into()], &[], &[], &[bad]).is_err());
    let a = Lease { kind: LeaseKind::Node, owner: "n1".into(), cidr: "10.64.0.50/32".parse().unwrap(), pinned: true };
    let b = Lease { owner: "n2".into(), ..a.clone() };
    assert!(allocate(&s, &["n1".into(), "n2".into()], &[], &[], &[a, b]).is_err());
}

#[test]
fn suggests_the_first_free_subnet() {
    let pool: Cidr = DEFAULT_POOL.parse().unwrap();
    let taken: Vec<Cidr> = vec!["10.64.0.0/16".parse().unwrap(), "10.65.3.0/24".parse().unwrap()];
    assert_eq!(suggest_subnet(pool, 16, &taken).unwrap().to_string(), "10.66.0.0/16");
    assert_eq!(suggest_subnet(pool, 24, &taken).unwrap().to_string(), "10.65.0.0/24");
    assert!(suggest_subnet("10.0.0.0/24".parse().unwrap(), 16, &[]).is_none());
}
fn key(c: char) -> String {
    format!("{}=", c.to_string().repeat(43))
}
fn node(id: &str, addr: &str, k: char, i: u8) -> MeshNode {
    MeshNode {
        id: id.into(),
        address: addr.into(),
        endpoint: None,
        public_key: Some(key(k)),
        mesh_ip: format!("10.64.0.{}/32", 16 + i).parse().unwrap(),
        block: format!("10.64.{}.0/24", 10 + i).parse().unwrap(),
        can_relay: true,
    }
}

#[test]
fn mesh_direct_nat_and_relay() {
    let s = spec("10.64.0.0/16");
    let cloud = node("cloud", "203.0.113.10", 'A', 0);
    let home = node("home", "192.168.1.20", 'B', 1);
    let lab = node("lab", "10.50.0.5", 'C', 2);
    let lab2 = node("lab2", "10.50.0.6", 'D', 3);
    let all = vec![cloud.clone(), home.clone(), lab.clone(), lab2.clone()];

    // The cloud node talks to everyone directly and relays.
    let (c, un) = plan_mesh(&s, "forgeabc", &all, "cloud").unwrap();
    assert!(un.is_empty());
    assert_eq!(c.peers.len(), 3);
    assert!(c.forward);
    assert!(c.peers.iter().all(|p| p.endpoint.is_none()), "NATed peers dial in");
    assert_eq!(c.address, "10.64.0.16/16");

    // A home node dials the cloud with keep-alive; lab traffic goes via the cloud relay.
    let (h, _) = plan_mesh(&s, "forgeabc", &all, "home").unwrap();
    assert_eq!(h.peers.len(), 1);
    let p = &h.peers[0];
    assert_eq!(p.endpoint.as_deref(), Some("203.0.113.10:51820"));
    assert_eq!(p.keepalive, Some(NAT_KEEPALIVE));
    assert!(p.allowed_ips.iter().any(|c| c.to_string() == "10.64.12.0/24"), "lab block via relay");
    assert!(!h.forward);

    // Nodes on the same private LAN connect directly.
    let (l, _) = plan_mesh(&s, "forgeabc", &all, "lab").unwrap();
    assert!(l.peers.iter().any(|p| p.public_key == key('D') && p.endpoint.as_deref() == Some("10.50.0.6:51820")));

    // A manual endpoint makes a home node public.
    let mut fwd = home.clone();
    fwd.endpoint = Some("home.example.net:51900".into());
    let (l2, _) = plan_mesh(&s, "forgeabc", &[cloud, fwd, lab.clone()], "lab").unwrap();
    assert!(l2.peers.iter().any(|p| p.endpoint.as_deref() == Some("home.example.net:51900")));

    // Without a public node, two NATed sites are unreachable for each other.
    let (_, un) = plan_mesh(&s, "forgeabc", &[home, lab], "home").unwrap();
    assert_eq!(un, vec!["lab".to_string()]);
}

#[test]
fn mesh_config_renders_and_validates() {
    let s = spec("10.64.0.0/16");
    let all = vec![node("a", "203.0.113.10", 'A', 0), node("b", "203.0.113.11", 'B', 1)];
    let (c, _) = plan_mesh(&s, "forgeabc", &all, "a").unwrap();
    c.validate().unwrap();
    let text = c.render("PRIVATE");
    assert!(text.contains("PrivateKey = PRIVATE"));
    assert!(text.contains("Endpoint = 203.0.113.11:51820"));
    assert!(text.contains("AllowedIPs = 10.64.0.17/32, 10.64.11.0/24"));
    let mut bad = c.clone();
    bad.peers[0].public_key = "x\nPostUp = rm -rf /".into();
    assert!(bad.validate().is_err(), "keys cannot inject config lines");
    let mut bad = c;
    bad.peers[0].endpoint = Some("a b:1".into());
    assert!(bad.validate().is_err());
    assert!(FabricOp::Key { iface: "../../etc".into() }.validate().is_err());
    assert_eq!(interface_name("3F2a-91bc-0000"), "forge3f2a91");
}

#[test]
fn hosts_block_is_replaced_and_removed() {
    let h = |n: &str, ip: [u8; 4]| crate::names::NameEntry { name: n.into(), ip: Ipv4Addr::from(ip).into() };
    let base = "127.0.0.1\tlocalhost\n::1\tlocalhost\n";
    let one = crate::names::render_block(base, "forge0", &[h("node-1.lab.forge.internal", [10, 64, 0, 16])]).unwrap();
    assert!(one.starts_with(base));
    assert!(one.contains("10.64.0.16\tnode-1.lab.forge.internal"));
    let two =
        crate::names::render_block(&one, "forge0", &[h("api.payments.lab.forge.internal", [10, 64, 1, 5])]).unwrap();
    assert!(!two.contains("node-1"), "the old block is replaced");
    assert_eq!(two.matches("# BEGIN orbyn-forge forge0").count(), 1);
    assert_eq!(crate::names::render_block(&two, "forge0", &[]).unwrap(), base, "an empty list removes the block");
    let crlf = crate::names::render_block("127.0.0.1 localhost\r\n", "forge0", &[h("a.b", [10, 0, 0, 1])]).unwrap();
    assert!(crlf.contains("\r\n# BEGIN") && crlf.ends_with("\r\n"));
    assert!(valid_hostname("api.payments.lab.forge.internal"));
    assert!(!valid_hostname("Bad_Name.forge.internal"));
    assert!(!valid_hostname("a..b"));
}
