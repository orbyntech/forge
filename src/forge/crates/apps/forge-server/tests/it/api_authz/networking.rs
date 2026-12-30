//! Cluster profiles and fabrics.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

use super::*;

#[tokio::test]
async fn cluster_profiles_validate_scope_and_feed_ingress_endpoints() {
    use forge_core::model::{AgentStatus, NodeRole};
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = &h.default_org;
    let (_, c) = admin.post("/api/v1/clusters", json!({"name": "lab"})).await;
    let cid = c["id"].as_str().unwrap().to_owned();
    let mut a = test_node(&h, "edge-a", NodeRole::Worker, AgentStatus::Online);
    let mut b = test_node(&h, "edge-b", NodeRole::Worker, AgentStatus::Online);
    let outsider = test_node(&h, "other", NodeRole::Worker, AgentStatus::Online);
    a.cluster_id = Some(cid.parse().unwrap());
    b.cluster_id = Some(cid.parse().unwrap());

    for s in [&a, &b, &outsider] {
        forge_core::ports::ServerRepository::create_server(&h.app.state.store, s).await.unwrap();
    }

    let profile = |edges: serde_json::Value, vips: serde_json::Value| {
        json!({
            "orchestrator": "swarm",
            "network": {"name": "forge-lab", "subnet": "10.42.1.0/24", "encrypted": true},
            "ingress": {"mode": "active_standby", "edges": edges, "failover": "vrrp",
                        "vrrp": {"vips": vips, "interface": "eth0", "router_id": 51}}
        })
    };
    let url = format!("/api/v1/clusters/{cid}/profile");
    let good = profile(
        json!([{"server_id": a.id, "role": "primary"}, {"server_id": b.id, "role": "backup"}]),
        json!(["10.0.0.100"]),
    );

    // Validation: two VIPs for active-standby, and a node outside the cluster.
    let two = profile(
        json!([{"server_id": a.id, "role": "primary"}, {"server_id": b.id, "role": "backup"}]),
        json!(["10.0.0.100", "10.0.0.101"]),
    );
    assert_eq!(admin.call(Method::PUT, &url, Some(two)).await.0, StatusCode::BAD_REQUEST);
    let foreign = profile(
        json!([{"server_id": a.id, "role": "primary"}, {"server_id": outsider.id, "role": "backup"}]),
        json!(["10.0.0.100"]),
    );
    assert_eq!(admin.call(Method::PUT, &url, Some(foreign)).await.0, StatusCode::BAD_REQUEST);

    let viewer = user_with_role(&h, &admin, "v@example.com", "customer", &format!("workspace:{ws}")).await;
    assert_eq!(viewer.call(Method::PUT, &url, Some(good.clone())).await.0, StatusCode::FORBIDDEN);
    let (s, body) = admin.call(Method::PUT, &url, Some(good)).await;
    assert_eq!(s, StatusCode::OK, "{body}");

    let (_, got) = admin.get(&url).await;
    assert_eq!(got["profile"]["ingress"]["mode"], "active_standby");
    assert!(got["status"].get("vrrp_auth").is_none(), "VRRP auth stays on the server");
    assert_eq!(got["members"].as_array().unwrap().len(), 2);

    // Applying touches edges: proxy.manage needs an MFA session.
    assert_eq!(admin.post(&format!("{url}/apply"), json!({})).await.0, StatusCode::FORBIDDEN);

    // A Forge service placed on edge-b (active) and edge-a (standby).
    let store = &h.app.state.store;
    let cluster_id: forge_core::ClusterId = cid.parse().unwrap();
    let wsid: forge_core::WorkspaceId = ws.parse().unwrap();
    let now = forge_core::Timestamp(1);
    let ns = forge_core::model::Environment {
        id: forge_core::EnvironmentId::new(),
        workspace_id: wsid,
        cluster_id: Some(cluster_id),
        project_id: None,
        name: "payments".into(),
        protected: false,
        created_at: now,
    };
    forge_core::ports::TenancyRepository::create_environment(store, &ns).await.unwrap();
    let app = forge_core::model::Service {
        id: forge_core::ServiceId::new(),
        workspace_id: wsid,
        environment_id: ns.id,
        name: "api".into(),
        runtime: forge_core::model::ServiceRuntime::from_name("service"),
        spec: json!({}),
        env: vec![],
        created_by: forge_core::Principal::User(forge_core::UserId::new()),
        created_at: now,
        updated_at: now,
        version: 0,
        source: String::new(),
        secrets_changed_at: None,
        adopted_from: None,
        adopted_id: None,
    };
    forge_core::ports::ServiceRepository::put_service(store, &app).await.unwrap();

    for (node, role) in [(&b, "active"), (&a, "standby")] {
        forge_core::ports::ServiceRepository::put_instance(
            store,
            &forge_core::model::ServiceInstance {
                service_id: app.id,
                server_id: node.id,
                role: role.parse().unwrap(),
                status: forge_core::model::InstanceStatus::Deployed,
                state: Some("active".into()),
                observed_at: Some(now),
                last_job_id: None,
                last_error: None,
                updated_at: now,
                desired: forge_core::model::InstanceDesired::Running,
                deployed_release: None,
                exit_code: None,
            },
        )
        .await
        .unwrap();
    }

    // An endpoint on the cluster takes its edges from the profile and resolves
    // typed targets; a service expands to its placements.
    let (s, site) = admin
        .post(
            "/api/v1/sites",
            json!({"name": "shop", "domains": ["shop.example.com"], "upstreams": [], "cluster_id": cid,
                   "targets": [{"kind": "node", "server_id": a.id, "port": 8080}, {"kind": "app", "service_id": app.id, "port": 9000}]}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{site}");
    assert_eq!(site["config"]["edges"].as_array().unwrap().len(), 2);
    assert_eq!(site["config"]["spec"]["upstreams"], json!(["edge-a:8080", "edge-b:9000"]));
    assert_eq!(site["config"]["spec"]["standby"], json!(["edge-a:9000"]));

    // With a cluster network, a node is reached on its mesh address only when
    // every edge is up in the same fabric (#18); else on its own address.
    let spec = json!({"spec": {"subnet": "10.64.0.0/16", "mode": "mesh", "domain": "lab.forge.internal"}});
    assert_eq!(admin.call(Method::PUT, &format!("/api/v1/clusters/{cid}/fabric"), Some(spec)).await.0, StatusCode::OK);
    let mut rec = forge_core::ports::FabricRepository::get_fabric(store, cluster_id).await.unwrap().unwrap();
    rec.status = json!({ "nodes": { b.id.to_string(): { "state": "ok" } } });
    forge_core::ports::FabricRepository::put_fabric(store, &rec).await.unwrap();
    let (_, routing) = admin.get(&format!("/api/v1/clusters/{cid}/routing")).await;
    let ep = &routing["endpoints"][0];
    assert_eq!(ep["domains"], json!(["shop.example.com"]), "{routing}");
    let svc = ep["targets"].as_array().unwrap().iter().find(|t| t["target"]["kind"] == "app").unwrap();
    assert_eq!(svc["internal_name"], "api.payments.lab.forge.internal");
    let ups = svc["upstreams"].as_array().unwrap();
    assert_eq!(ups.len(), 2);
    let addr_of = |id: &str| ups.iter().find(|u| u["server_id"] == id).unwrap()["address"].as_str().unwrap().to_owned();

    // edge-a's mesh is not up: it cannot reach edge-b's mesh address.
    assert_eq!(addr_of(&b.id.to_string()), "edge-b:9000", "{routing}");
    assert_eq!(addr_of(&a.id.to_string()), "edge-a:9000", "mesh not up on edge-a: its own address");

    // Both edges up in the fabric: both nodes on their mesh addresses.
    rec.status = json!({ "nodes": { a.id.to_string(): { "state": "ok" }, b.id.to_string(): { "state": "ok" } } });
    forge_core::ports::FabricRepository::put_fabric(store, &rec).await.unwrap();
    let (_, routing) = admin.get(&format!("/api/v1/clusters/{cid}/routing")).await;
    let svc = routing["endpoints"][0]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "app")
        .unwrap()
        .clone();

    for u in svc["upstreams"].as_array().unwrap() {
        assert!(u["address"].as_str().unwrap().starts_with("10.64."), "{routing}");
    }

    // Issue #26: preview takes the endpoint body and shows the upstreams each
    // target resolves to, with the same address rule; nothing is stored.
    let body = json!({"name": "shop-preview", "domains": ["preview.example.com"], "upstreams": [], "cluster_id": cid,
                      "edges": [], "targets": [{"kind": "app", "service_id": app.id, "port": 9000}]});
    let (s, p) = admin.post("/api/v1/sites/preview", body.clone()).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!(p["edges"].as_array().unwrap().len(), 2, "edges from the profile: {p}");
    let ups = p["targets"][0]["upstreams"].as_array().unwrap();
    assert_eq!(ups.len(), 2, "{p}");
    assert!(ups.iter().all(|u| u["address"].as_str().unwrap().starts_with("10.64.")), "{p}");
    assert!(p["http"].as_str().unwrap().contains("10.64."), "{p}");
    let sites = forge_core::ports::SiteRepository::list_sites(store).await.unwrap();
    assert!(sites.iter().all(|s| s.name != "shop-preview"), "preview stores nothing");
    let mut foreign = body.clone();
    foreign["targets"] = json!([{"kind": "app", "service_id": forge_core::ServiceId::new(), "port": 9000}]);
    assert_eq!(admin.post("/api/v1/sites/preview", foreign).await.0, StatusCode::BAD_REQUEST, "unknown service");

    let (_, audit) = admin.get("/api/v1/audit?limit=50").await;
    assert!(audit.to_string().contains("cluster.profile.update"));
}

#[tokio::test]
async fn fabric_suggests_allocates_pins_and_rejects_overlap() {
    use forge_core::model::{AgentStatus, NodeRole};
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = &h.default_org;
    let (_, c) = admin.post("/api/v1/clusters", json!({"name": "lab"})).await;
    let cid = c["id"].as_str().unwrap().to_owned();
    let (_, c2) = admin.post("/api/v1/clusters", json!({"name": "uat"})).await;
    let cid2 = c2["id"].as_str().unwrap().to_owned();
    let mut a = test_node(&h, "n-a", NodeRole::Worker, AgentStatus::Online);
    a.cluster_id = Some(cid.parse().unwrap());
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &a).await.unwrap();

    let (s, sug) = admin.post(&format!("/api/v1/clusters/{cid}/fabric/suggest"), json!({"prefix": 16})).await;
    assert_eq!(s, StatusCode::OK, "{sug}");
    assert_eq!(sug["subnet"], "10.64.0.0/16");
    assert_eq!(sug["domain"], "lab.local");

    let url = format!("/api/v1/clusters/{cid}/fabric");
    let spec = json!({"subnet": "10.64.0.0/16", "mode": "mesh", "domain": "lab.forge.internal"});
    let viewer = user_with_role(&h, &admin, "v@example.com", "customer", &format!("workspace:{ws}")).await;
    assert_eq!(viewer.call(Method::PUT, &url, Some(json!({"spec": spec}))).await.0, StatusCode::FORBIDDEN);

    // Routed mode is retired: refused on save; a stored one shows as mesh.
    let routed = json!({"spec": {"subnet": "10.64.0.0/16", "mode": "routed", "domain": "lab.forge.internal"}});
    assert_eq!(admin.call(Method::PUT, &url, Some(routed)).await.0, StatusCode::BAD_REQUEST);
    let (s, body) = admin.call(Method::PUT, &url, Some(json!({"spec": spec}))).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let store = &h.app.state.store;
    let mut rec = forge_core::ports::FabricRepository::get_fabric(store, cid.parse().unwrap()).await.unwrap().unwrap();
    rec.spec["mode"] = json!("routed");
    forge_core::ports::FabricRepository::put_fabric(store, &rec).await.unwrap();
    assert_eq!(admin.get(&url).await.1["spec"]["mode"], "mesh");

    let (_, got) = admin.get(&url).await;
    let leases = got["leases"].as_array().unwrap();
    assert!(leases.iter().any(|l| l["kind"] == "node" && l["cidr"] == "10.64.0.16/32"), "{got}");
    assert!(leases.iter().any(|l| l["kind"] == "block" && l["cidr"] == "10.64.10.0/24"), "{got}");

    // A pin moves the node and is kept; one outside its range is refused.
    let pin = json!({"spec": spec, "pins": [{"kind": "node", "owner": a.id, "cidr": "10.64.0.200/32"}]});
    assert_eq!(admin.call(Method::PUT, &url, Some(pin)).await.0, StatusCode::OK);
    let (_, got) = admin.get(&url).await;
    assert!(got["leases"].as_array().unwrap().iter().any(|l| l["cidr"] == "10.64.0.200/32" && l["pinned"] == true));
    let bad = json!({"spec": spec, "pins": [{"kind": "node", "owner": a.id, "cidr": "10.64.1.5/32"}]});
    assert_eq!(admin.call(Method::PUT, &url, Some(bad)).await.0, StatusCode::BAD_REQUEST);

    // Another cluster cannot take an overlapping subnet; the next suggestion skips it.
    let url2 = format!("/api/v1/clusters/{cid2}/fabric");
    let clash = json!({"spec": {"subnet": "10.64.5.0/24", "mode": "mesh", "domain": "uat.forge.internal"}});
    assert_eq!(admin.call(Method::PUT, &url2, Some(clash)).await.0, StatusCode::CONFLICT);
    let (_, sug) = admin.post("/api/v1/fabric/suggest", json!({"prefix": 16, "name": "uat"})).await;
    assert_eq!(sug["subnet"], "10.65.0.0/16");

    // Applying changes host networking on the members: server.command needs MFA.
    assert_eq!(admin.post(&format!("{url}/apply"), json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(viewer.post(&format!("{url}/apply"), json!({})).await.0, StatusCode::FORBIDDEN);

    // A plan that was never applied can be deleted without touching nodes.
    let (s, body) = admin.call(Method::DELETE, &url, None).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(admin.get(&url).await.1["spec"], serde_json::Value::Null);
}

/// Issue #24: moving a node between clusters makes every member of the old
/// and the new fabric due at once, so their next desired config includes (or
/// drops) the node without waiting for the periodic recheck.
#[tokio::test]
async fn moving_a_node_resyncs_every_member_of_both_fabrics() {
    use forge_core::model::{AgentStatus, NodeRole};
    use forge_core::ports::{FabricRepository, ServerRepository};
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let store = &h.app.state.store;
    let mut ids = Vec::new();

    for (name, subnet) in [("lab", "10.64.0.0/16"), ("uat", "10.65.0.0/16")] {
        let (_, c) = admin.post("/api/v1/clusters", json!({"name": name})).await;
        let cid: forge_core::ClusterId = c["id"].as_str().unwrap().parse().unwrap();
        let spec = json!({"spec": {"subnet": subnet, "mode": "mesh", "domain": format!("{name}.forge.internal")}});
        let (s, b) = admin.call(Method::PUT, &format!("/api/v1/clusters/{cid}/fabric"), Some(spec)).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        ids.push(cid);
    }

    let (lab, uat) = (ids[0], ids[1]);

    // Offline members: the background pass leaves their schedules alone.
    let mut nodes = Vec::new();

    for (name, c) in [("a", lab), ("b", lab), ("c", uat), ("d", uat)] {
        let mut n = test_node(&h, name, NodeRole::Worker, AgentStatus::Offline);
        n.cluster_id = Some(c);
        store.create_server(&n).await.unwrap();
        nodes.push(n);
    }

    for c in [lab, uat] {
        let mut rec = store.get_fabric(c).await.unwrap().unwrap();
        let mut st = serde_json::Map::new();

        for n in nodes.iter().filter(|n| n.cluster_id == Some(c)) {
            st.insert(n.id.to_string(), json!({"state": "ok", "next_at": i64::MAX / 2, "public_key": "K"}));
        }

        rec.status = json!({ "nodes": st });
        rec.leases = json!([]);
        store.put_fabric(&rec).await.unwrap();
    }

    let moved = &nodes[2];
    let (s, b) =
        admin.call(Method::PATCH, &format!("/api/v1/servers/{}", moved.id), Some(json!({"cluster_id": lab}))).await;
    assert_eq!(s, StatusCode::OK, "{b}");

    for (c, members) in [(lab, vec![&nodes[0], &nodes[1]]), (uat, vec![&nodes[3]])] {
        let rec = store.get_fabric(c).await.unwrap().unwrap();

        for n in members {
            assert_eq!(
                rec.status["nodes"][n.id.to_string()]["next_at"],
                0,
                "{} due now in {c}: {}",
                n.hostname,
                rec.status
            );
        }
    }

    let leases = store.get_fabric(lab).await.unwrap().unwrap().leases.to_string();
    assert!(leases.contains(&moved.id.to_string()), "the new member has an address in lab: {leases}");
    let leases = store.get_fabric(uat).await.unwrap().unwrap().leases.to_string();
    assert!(!leases.contains(&moved.id.to_string()), "and none left in uat: {leases}");
}
