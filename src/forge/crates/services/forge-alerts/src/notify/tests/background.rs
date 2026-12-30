//! What an alert email says around the alarm (D-354), read from a real store.

use forge_core::alerts::AlertRule;
use forge_core::model::{
    AgentStatus, Environment, InstanceDesired, InstanceRole, InstanceStatus, Project, Runtime, Server, Service,
    ServiceInstance, ServiceRuntime, Workspace,
};
use forge_core::ports::{ProjectRepository, ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::{EnvironmentId, ProjectId, ServiceId};

use super::*;
use crate::notify::background::ServiceCopy;

impl Env {
    async fn workspace(&self) {
        let w = Workspace { id: self.ws, name: "Shop".into(), slug: "shop".into(), created_at: self.now() };
        self.store.create_workspace(&w).await.unwrap();
    }

    async fn node(&self, name: &str) -> ServerId {
        let node = Server {
            id: ServerId::new(),
            workspace_id: self.ws,
            environment_id: None,
            cluster_id: None,
            role: Default::default(),
            display_name: Some(name.into()),
            hostname: format!("{name}.example.com"),
            os: "linux".into(),
            arch: "x86_64".into(),
            agent_version: "0".into(),
            status: AgentStatus::Online,
            last_seen_at: Some(self.now()),
            cert_serial: None,
            cert_not_after: None,
            created_at: self.now(),
            drained: false,
        };
        self.store.create_server(&node).await.unwrap();

        node.id
    }

    async fn project_environment(&self, project: &str, name: &str) -> EnvironmentId {
        let p = Project {
            id: ProjectId::new(),
            workspace_id: self.ws,
            name: project.into(),
            description: String::new(),
            owner: None,
            color: None,
            created_at: self.now(),
        };
        self.store.create_project(&p).await.unwrap();
        let env = Environment {
            id: EnvironmentId::new(),
            workspace_id: self.ws,
            project_id: Some(p.id),
            cluster_id: None,
            name: name.into(),
            protected: false,
            created_at: self.now(),
        };
        self.store.create_environment(&env).await.unwrap();

        env.id
    }

    async fn service(&self, env: EnvironmentId, name: &str, spec: serde_json::Value) -> ServiceId {
        let s = Service {
            id: ServiceId::new(),
            workspace_id: self.ws,
            environment_id: env,
            name: name.into(),
            runtime: ServiceRuntime::Known(Runtime::Container),
            spec,
            env: Vec::new(),
            created_by: self.who.clone(),
            created_at: self.now(),
            updated_at: self.now(),
            version: 0,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        };
        self.store.put_service(&s).await.unwrap();

        s.id
    }

    async fn copy(&self, service: ServiceId, node: ServerId, status: InstanceStatus, state: &str) {
        let i = ServiceInstance {
            service_id: service,
            server_id: node,
            role: InstanceRole::Active,
            status,
            state: Some(state.into()),
            observed_at: Some(self.now()),
            last_job_id: None,
            last_error: None,
            updated_at: self.now(),
            desired: InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        };
        self.store.put_instance(&i).await.unwrap();
    }

    async fn rule(&self, id: AlertRuleId, subject: &str, spec: serde_json::Value) {
        let rule = AlertRule {
            id,
            workspace_id: self.ws,
            name: "Disk almost full".into(),
            description: String::new(),
            enabled: true,
            severity: Severity::Warning,
            scope: RuleScope::Servers { ids: vec![] },
            subject: subject.into(),
            spec,
            revision: 1,
            created_by: self.who.clone(),
            created_at: Timestamp(self.now().0 - 60 * MIN),
            updated_at: self.now(),
        };
        self.store.create_rule(&rule).await.unwrap();
    }

    /// The mail channel with a policy that reminds every 30 minutes.
    async fn mails_with_reminders(&self) {
        let c = self.email().await;
        let input = PolicyInput { repeat_interval_secs: Some(1800), ..self.policy_input(&[&c]) };
        self.n.create_policy(self.ws, input, self.who.clone()).await.unwrap();
    }

    async fn send(&self) -> OutboundMail {
        self.n.plan().await.unwrap();
        assert_eq!(self.n.dispatch().await.unwrap().sent, 1);

        self.mailer.mails().pop().unwrap()
    }
}

/// An alarm on `resource` as the evaluator writes it.
fn alarm(e: &Env, resource: EntityRef, node: Option<ServerId>, subject: &str, value: serde_json::Value) -> Alarm {
    Alarm {
        id: AlarmId::new(),
        workspace_id: e.ws,
        rule_id: AlertRuleId::new(),
        rule_revision: 1,
        title: "Disk almost full".into(),
        severity: Severity::Critical,
        fingerprint: format!("fp-{resource}"),
        resource,
        server: node,
        subject: subject.into(),
        state: AlarmState::Firing,
        fired_value: value,
        fired_at: e.now(),
        resolved_at: None,
        end_reason: None,
        acknowledged_by: None,
        acknowledged_at: None,
        previous: None,
    }
}

#[tokio::test]
async fn a_mail_about_a_service_knows_its_place_its_copies_and_its_neighbours() {
    let e = env().await;
    e.workspace().await;
    let (a, b) = (e.node("lab-a").await, e.node("lab-b").await);
    let env = e.project_environment("shop", "production").await;
    let other = e.project_environment("bank", "live").await;
    let web = e.service(env, "shop-web", json!({ "volumes": ["/srv/data:/data"] })).await;
    let cache = e.service(env, "shop-cache", json!({})).await;
    let secret = e.service(other, "ledger", json!({})).await;
    e.copy(web, a, InstanceStatus::Stranded, "running").await;
    e.copy(web, b, InstanceStatus::Deployed, "running").await;
    e.copy(cache, a, InstanceStatus::Deployed, "running").await;
    e.copy(secret, a, InstanceStatus::Deployed, "running").await;

    let c = e.email().await;
    e.policy(&[&c]).await;
    let stranded = json!({"type": "state", "value": "stranded"});
    let x = alarm(&e, EntityRef::new(EntityKind::Service, web), Some(a), "app.deploy.status", stranded);
    e.store.open_alarm(&x, &e.event(&x, "fired")).await.unwrap();
    e.n.plan().await.unwrap();
    let d = e.only().await;
    let bg = e.n.background(&d, Some(&x)).await;
    let s = bg.service.unwrap();
    assert_eq!(s.place.as_deref(), Some("shop / production"));
    assert_eq!(
        s.copies,
        [
            ServiceCopy { node: "lab-a".into(), here: true, up: None },
            ServiceCopy { node: "lab-b".into(), here: false, up: Some(true) },
        ]
    );
    assert!(s.kept_by_data, "it has a volume and nobody chose to move it");
    assert_eq!(s.stopped_on_purpose, Some(false));

    // A person who may see this service may not see the other project.
    assert_eq!(s.neighbours, ["shop-cache"]);
    let mail = e.send().await;
    assert!(mail.body.contains("Nothing was moved"), "{}", mail.body);
    assert!(!mail.body.contains("ledger") && !mail.html.unwrap().contains("ledger"));
    assert!(!mail.icons.is_empty(), "the pictures go with the mail");
}

#[tokio::test]
async fn a_disk_mail_shows_the_limit_and_the_room_left_and_counts_earlier_times() {
    let e = env().await;
    e.workspace().await;
    let node = e.node("lab-a").await;
    let subject = "node.disk.used_percent";
    let value = json!({"type": "num", "value": 97.5});
    let mut x = alarm(&e, EntityRef::new(EntityKind::Server, node), None, subject, value);
    let spec = json!({
        "trigger": {"kind": "threshold", "cmp": "gt", "value": 85.0},
        "mode": {"mode": "immediate"},
        "recovery": {"hold_ms": 0},
    });
    assert!(crate::parse_spec(&spec).is_ok(), "{:?}", crate::parse_spec(&spec));
    e.rule(x.rule_id, subject, spec).await;
    e.store.open_alarm(&x, &e.event(&x, "fired")).await.unwrap();
    e.advance(5 * MIN);
    e.resolve(&x).await;
    e.n.plan().await.unwrap();
    e.advance(5 * MIN);

    e.mails_with_reminders().await;
    x.id = AlarmId::new();
    x.fired_at = e.now();
    e.store.open_alarm(&x, &e.event(&x, "fired")).await.unwrap();
    let first = e.send().await;
    assert!(first.body.contains("above 85%"), "{}", first.body);
    assert!(first.body.contains("(5 GB of 200 GB free), the rule warns from 85%"), "{}", first.body);
    assert!(first.body.contains("In the last 7 days: 2nd time"), "{}", first.body);

    e.advance(30 * MIN);
    let second = e.send().await;
    assert!(second.subject.starts_with("[prod] [REMINDER] "), "{}", second.subject);
    e.advance(30 * MIN);
    let third = e.send().await;
    assert!(third.body.contains("This is the second reminder. The next one comes at "), "{}", third.body);
    assert!(third.body.contains("First mail about it") && third.body.contains("First reminder"), "{}", third.body);

    // The rule changed since: its limit is no longer the alarm's.
    let mut rule = e.store.get_rule(x.rule_id).await.unwrap();
    rule.revision = 2;
    e.store.update_rule(&rule).await.unwrap();
    let d = e.deliveries().await.pop().unwrap();
    assert_eq!(e.n.background(&d, Some(&x)).await.rule.unwrap().limit, None);
}

/// The mail goes out when nothing around the alarm can be read any more.
#[tokio::test]
async fn a_mail_goes_out_without_any_facts() {
    let e = env().await;
    let c = e.email().await;
    e.policy(&[&c]).await;
    let gone = EntityRef::new(EntityKind::Service, ServiceId::new());
    let x = alarm(&e, gone, Some(ServerId::new()), "app.instance.state", json!({"type": "state", "value": "exited"}));
    e.store.open_alarm(&x, &e.event(&x, "fired")).await.unwrap();
    assert_eq!(e.send().await.subject, "[prod] [FIRING] web-01 has stopped");
}
