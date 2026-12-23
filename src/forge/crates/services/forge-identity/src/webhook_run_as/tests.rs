use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use forge_core::model::User;
use forge_core::permissions::{AccessPolicy, PermissionRepository, PrincipalLiveness, ProfileAssignment};
use forge_core::ports::UserRepository;
use forge_core::{
    Action, Clock, DomainError, DomainResult, EntityKind, EntityRef, GroupId, ManualClock, PermissionProfileId,
    Principal, ProfileAssignmentId, Role, ServiceId, Timestamp, UserId,
};
use forge_store::Store;

use super::{NewRunAs, WEBHOOK_ROLE, WebhookRunAs, account_name};

/// Records what the engine was told; grants nothing itself.
#[derive(Debug, Default)]
struct Engine {
    links: Mutex<Vec<(UserId, EntityRef)>>,
    inactive: Mutex<HashSet<UserId>>,
}

impl AccessPolicy for Engine {
    fn role_actions(&self, role: Role) -> DomainResult<Vec<Action>> {
        Ok(match role {
            Role::Developer => vec![Action::Deploy, Action::StackManage, Action::View],
            _ => vec![Action::View],
        })
    }

    fn add_profile_revision(&self, _: PermissionProfileId, _: u32, _: &[Action]) -> DomainResult<()> {
        Ok(())
    }

    fn link_assignment(&self, a: &ProfileAssignment, _: u32) -> DomainResult<()> {
        let user = a.user_id.ok_or_else(|| DomainError::Invalid("no user".into()))?;
        self.links.lock().map_err(DomainError::internal)?.push((user, a.scope.clone()));

        Ok(())
    }

    fn unlink_assignment(&self, _: ProfileAssignmentId) -> DomainResult<()> {
        Ok(())
    }

    fn set_memberships(&self, _: &[(GroupId, UserId)]) {}

    fn add_member(&self, _: GroupId, _: UserId) {}

    fn remove_member(&self, _: GroupId, _: UserId) {}

    fn drop_group(&self, _: GroupId) {}
}

impl PrincipalLiveness for Engine {
    fn load_liveness(&self, _: &[UserId], _: &[(UserId, UserId)]) {}

    fn deactivate(&self, user: UserId) {
        if let Ok(mut s) = self.inactive.lock() {
            s.insert(user);
        }
    }

    fn reactivate(&self, user: UserId) {
        if let Ok(mut s) = self.inactive.lock() {
            s.remove(&user);
        }
    }

    fn set_owner(&self, _: UserId, _: UserId) {}

    fn is_inactive(&self, user: UserId) -> bool {
        self.inactive.lock().is_ok_and(|s| s.contains(&user))
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    engine: Arc<Engine>,
    run_as: WebhookRunAs,
    person: User,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000_000)));
    let engine = Arc::new(Engine::default());
    crate::access::load(&store, engine.as_ref(), clock.now()).await.unwrap();

    let person = User {
        id: UserId::new(),
        username: Some("dana".into()),
        email: None,
        display_name: "Dana".into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    };
    store.create_user(&person).await.unwrap();

    let run_as = WebhookRunAs {
        accounts: Arc::new(store.clone()),
        users: Arc::new(store.clone()),
        policy: engine.clone(),
        liveness: engine.clone(),
        clock,
    };

    Fixture { _dir: dir, store, engine, run_as, person }
}

#[test]
fn account_names_are_valid_service_account_names() {
    let id = UserId::new();
    let hex: String = id.to_string().chars().filter(char::is_ascii_hexdigit).take(6).collect();

    assert_eq!(account_name("Deploy shop (prod)!", id), format!("wh-deploy-shop-prod-{hex}"));
    assert_eq!(account_name("---", id), format!("wh-{hex}"));
    assert_eq!(account_name("Ünïcode only ✓", id), format!("wh-n-code-only-{hex}"));

    let long = account_name(&"a".repeat(200), id);
    assert!(long.len() <= 40, "{long}");

    for name in [account_name("x y", id), long] {
        assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{name}");
        assert!(!name.ends_with('-') && (3..=40).contains(&name.len()), "{name}");
    }
}

#[tokio::test]
async fn a_person_cannot_be_run_as() {
    let f = fixture().await;
    let err = f.run_as.check(f.person.id).await.err();

    assert!(matches!(err, Some(DomainError::Invalid(_))), "{err:?}");
}

#[tokio::test]
async fn a_new_account_may_act_only_at_the_target() {
    let f = fixture().await;
    let target = EntityRef::new(EntityKind::Service, ServiceId::new());
    let by = Principal::User(f.person.id);
    let p = f
        .run_as
        .provision(&NewRunAs { webhook_name: "ci", owner: f.person.id, by: &by, scope: target.clone() })
        .await
        .unwrap();

    // One assignment, of the webhook role's built-in profile, at the target.
    let mine: Vec<ProfileAssignment> =
        f.store.list_assignments().await.unwrap().into_iter().filter(|a| a.user_id == Some(p.user.id)).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].scope, target);
    assert_eq!(p.profile.name, forge_core::permissions::builtin_name(WEBHOOK_ROLE));
    assert_eq!(f.engine.links.lock().unwrap().as_slice(), &[(p.user.id, target)]);

    // It is a service account the person owns, and it may run a webhook.
    let sa = f.run_as.check(p.user.id).await.unwrap();
    assert_eq!(sa.owner_id, f.person.id);
    assert!(p.user.username.as_deref().is_some_and(|u| u.starts_with("svc-wh-ci-")));

    // Withdrawn, it is disabled and can no longer run one.
    f.run_as.withdraw(&p).await;
    assert!(f.store.get_user(p.user.id).await.unwrap().disabled);
    assert!(f.run_as.check(p.user.id).await.is_err());
    assert!(f.store.list_assignments().await.unwrap().iter().all(|a| a.user_id != Some(p.user.id)));
}

#[tokio::test]
async fn a_service_account_cannot_own_one() {
    let f = fixture().await;
    let by = Principal::User(f.person.id);
    let scope = EntityRef::new(EntityKind::Service, ServiceId::new());
    let p =
        f.run_as.provision(&NewRunAs { webhook_name: "a", owner: f.person.id, by: &by, scope: scope.clone() }).await;
    let owner = p.unwrap().user.id;
    let err = f.run_as.provision(&NewRunAs { webhook_name: "b", owner, by: &by, scope }).await.err();

    assert!(matches!(err, Some(DomainError::Invalid(_))), "{err:?}");
}
