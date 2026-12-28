//! Requests that other people decide, and break-glass (D-336).
//!
//! An approval is for exactly one thing: this person, node, account, command
//! and input. It is used once, and it never gives access that the person
//! does not have: whoever uses it is checked again.

use std::collections::HashSet;
use std::sync::Arc;

use forge_core::permissions::PermissionRepository;
use forge_core::ports::SettingsRepository;
use forge_core::remote_requests::{
    ApprovalTimes, BreakGlass, Decision, Need, RemoteAlarm, RemoteAlarms, RemoteEvent, RemoteRequest,
    RemoteRequestRepository, RequestFilter, RequestKind, RequestStatus, TIMES_SETTING, Wanted, checked_reason,
};
use forge_core::{Clock, DomainError, DomainResult, GroupId, RemoteRequestId, ServerId, UserId, WorkspaceId};
use forge_secrets::crypto::sha256_hex;

use crate::Directory;

/// The most requests of one person that wait at the same time.
const MOST_WAITING: u32 = 20;
/// How often requests whose time passed are ended.
const SWEEP: std::time::Duration = std::time::Duration::from_secs(20);
const MINUTE: std::time::Duration = std::time::Duration::from_secs(60);

/// The ports [`Approvals`] reads and writes.
#[derive(Debug)]
pub struct ApprovalPorts {
    pub requests: Arc<dyn RemoteRequestRepository>,
    pub groups: Arc<dyn PermissionRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    /// Tells people that something waits for them.
    pub alarms: Arc<dyn RemoteAlarms>,
    pub names: Arc<Directory>,
    pub clock: Arc<dyn Clock>,
}

/// What somebody asks others to decide.
#[derive(Debug, Clone)]
pub struct NewRequest {
    pub workspace: WorkspaceId,
    pub wanted: Wanted,
    /// The command with secrets masked.
    pub command: Option<String>,
    pub stdin_bytes: u64,
    pub reason: Option<String>,
    pub needs: Vec<Need>,
}

/// Why somebody may not decide a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotYours {
    /// They asked for it.
    Requester,
    /// Their own service account asked for it.
    Owner,
    /// Only people decide, not service accounts.
    ServiceAccount,
    /// Every approval it needs comes from a group they are not in.
    Group,
}

impl NotYours {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requester => "you asked for this yourself, so somebody else must decide",
            Self::Owner => "your own service account asked for this, so somebody else must decide",
            Self::ServiceAccount => "a service account cannot decide; a person must",
            Self::Group => "this needs an approval from a group you are not in",
        }
    }
}

/// What an alarm is about.
struct About {
    event: RemoteEvent,
    key: String,
    workspace: WorkspaceId,
    server: Option<ServerId>,
    user: UserId,
}

/// Keeps requests and decisions.
#[derive(Debug)]
pub struct Approvals {
    ports: ApprovalPorts,
}

/// The same for the same request, and different when anything changes.
fn fingerprint(wanted: &Wanted) -> DomainResult<String> {
    let text = serde_json::to_vec(wanted).map_err(DomainError::internal)?;

    Ok(sha256_hex(&text))
}

/// Whether the people who approved meet every need.
fn met(needs: &[Need], approved: &[UserId], memberships: &HashSet<(GroupId, UserId)>) -> bool {
    let counts = |need: &Need, user: &UserId| need.group.is_none_or(|g| memberships.contains(&(g, *user)));

    needs.iter().all(|n| approved.iter().filter(|u| counts(n, u)).count() >= usize::from(n.approvers))
}

impl Approvals {
    #[must_use]
    pub fn new(ports: ApprovalPorts) -> Self {
        Self { ports }
    }

    #[must_use]
    pub fn repository(&self) -> &dyn RemoteRequestRepository {
        self.ports.requests.as_ref()
    }

    pub async fn times(&self) -> DomainResult<ApprovalTimes> {
        let stored = self.ports.settings.get_setting(TIMES_SETTING).await?;

        stored.map_or_else(|| Ok(ApprovalTimes::default()), |s| serde_json::from_str(&s).map_err(DomainError::internal))
    }

    pub async fn set_times(&self, times: ApprovalTimes) -> DomainResult<()> {
        let text = serde_json::to_string(&times.check()?).map_err(DomainError::internal)?;

        self.ports.settings.put_setting(TIMES_SETTING, &text, self.ports.clock.now()).await
    }

    /// The request that waits for, or approves, exactly this.
    pub async fn find(&self, wanted: &Wanted) -> DomainResult<Option<RemoteRequest>> {
        self.ports.requests.live_remote_request(&fingerprint(wanted)?, self.ports.clock.now()).await
    }

    pub async fn get(&self, id: RemoteRequestId) -> DomainResult<RemoteRequest> {
        self.ports.requests.get_remote_request(id).await?.ok_or_else(|| DomainError::NotFound("request".into()))
    }

    /// Asks others to decide. The second value is `false` when the same
    /// request waits already; it is then returned.
    pub async fn ask(&self, new: NewRequest) -> DomainResult<(RemoteRequest, bool)> {
        if let Some(live) = self.find(&new.wanted).await? {
            return Ok((live, false));
        }

        let now = self.ports.clock.now();

        if self.ports.requests.count_pending_requests(new.wanted.requester, now).await? >= MOST_WAITING {
            return Err(DomainError::Conflict(format!("{MOST_WAITING} of your requests are waiting already")));
        }

        let answer = MINUTE * self.times().await?.answer_minutes;
        let request = RemoteRequest {
            id: RemoteRequestId::new(),
            workspace_id: new.workspace,
            fingerprint: fingerprint(&new.wanted)?,
            wanted: new.wanted,
            command: new.command,
            stdin_bytes: new.stdin_bytes,
            reason: new.reason.as_deref().map(checked_reason).transpose()?,
            needs: new.needs,
            status: RequestStatus::Pending,
            created_at: now,
            expires_at: now.plus(answer),
            settled_at: None,
            used_at: None,
            session: None,
        };
        self.ports.requests.add_remote_request(&request).await?;
        let what = described(request.wanted.kind, &request.wanted.account);
        let about = About {
            event: RemoteEvent::Request,
            key: request.id.to_string(),
            workspace: request.workspace_id,
            server: request.wanted.server_id,
            user: request.wanted.requester,
        };
        self.tell(&about, &format!("asks for {what}")).await;

        Ok((request, true))
    }

    /// Raises the alarm for something that needs attention. A failure is
    /// logged: it must not undo what happened.
    async fn tell(&self, about: &About, did: &str) {
        let told = async {
            let names = self.ports.names.names().await?;
            let place = about.server.map_or_else(String::new, |s| format!(" on {}", names.server(s)));

            self.ports
                .alarms
                .raise(&RemoteAlarm {
                    event: about.event,
                    key: about.key.clone(),
                    workspace_id: about.workspace,
                    server_id: about.server,
                    user_id: about.user,
                    text: format!("{} {did}{place}", names.user(about.user)),
                })
                .await
        };

        if let Err(e) = told.await {
            tracing::error!(error = %e, key = %about.key, "an alarm about a request or break-glass was not raised");
        }
    }

    async fn settled(&self, event: RemoteEvent, workspace: WorkspaceId, key: &str, why: &str) {
        if let Err(e) = self.ports.alarms.settle(event, workspace, key, why).await {
            tracing::warn!(error = %e, %key, "an alarm about a request or break-glass stays open");
        }
    }

    async fn request_settled(&self, r: &RemoteRequest) {
        let why = match r.status {
            RequestStatus::Pending => return,
            RequestStatus::Approved | RequestStatus::Used => "approved",
            RequestStatus::Denied => "denied",
            RequestStatus::Cancelled => "the requester took it back",
            RequestStatus::Expired => "nobody answered in time",
        };

        self.settled(RemoteEvent::Request, r.workspace_id, &r.id.to_string(), why).await;
    }

    async fn memberships(&self) -> DomainResult<HashSet<(GroupId, UserId)>> {
        Ok(self.ports.groups.list_memberships().await?.into_iter().collect())
    }

    /// Why `approver` may not decide this; `None` when they may. The caller
    /// also checks `remote.approve`.
    pub async fn not_theirs(&self, request: &RemoteRequest, approver: UserId) -> DomainResult<Option<NotYours>> {
        let requester = request.wanted.requester;

        if requester == approver {
            return Ok(Some(NotYours::Requester));
        }

        if self.ports.groups.get_service_account(approver).await?.is_some() {
            return Ok(Some(NotYours::ServiceAccount));
        }

        if self.ports.groups.get_service_account(requester).await?.is_some_and(|a| a.owner_id == approver) {
            return Ok(Some(NotYours::Owner));
        }

        let memberships = self.memberships().await?;
        let counts = |n: &Need| n.group.is_none_or(|g| memberships.contains(&(g, approver)));

        // Somebody outside every group can still say no through `deny`, but
        // their yes would count for nothing.
        Ok((!request.needs.iter().any(counts)).then_some(NotYours::Group))
    }

    /// Whether the approvals of `request` meet `needs`, which the rules ask
    /// for now and may have changed since it was made.
    pub async fn covers(&self, request: &RemoteRequest, needs: &[Need]) -> DomainResult<bool> {
        let approved = self.approvers(request.id).await?;

        Ok(met(needs, &approved, &self.memberships().await?))
    }

    async fn approvers(&self, id: RemoteRequestId) -> DomainResult<Vec<UserId>> {
        let decisions = self.ports.requests.remote_decisions(&[id]).await?;

        Ok(decisions.into_iter().filter(|d| d.approve).map(|d| d.approver).collect())
    }

    /// Notes what `approver` decided; one "no" ends the request. Returns it
    /// as it stands then. The caller checked [`Self::not_theirs`].
    pub async fn decide(
        &self,
        id: RemoteRequestId,
        approver: UserId,
        approve: bool,
        note: Option<&str>,
    ) -> DomainResult<RemoteRequest> {
        let now = self.ports.clock.now();
        let note = note.map(checked_reason).transpose()?;
        let requests = &self.ports.requests;

        if !requests.add_remote_decision(&Decision { request: id, approver, approve, note, at: now }).await? {
            return Err(DomainError::Conflict(
                "you decided this already, or it is not waiting for an answer any more".into(),
            ));
        }

        let request = self.get(id).await?;

        // Not atomic with the decision, and need not be: of several
        // approvers at the same time, the last one sees all decisions.
        if !approve {
            requests.settle_remote_request(id, RequestStatus::Denied, now, request.expires_at).await?;
        } else if self.covers(&request, &request.needs).await? {
            let until = now.plus(MINUTE * self.times().await?.use_minutes);
            requests.settle_remote_request(id, RequestStatus::Approved, now, until).await?;
        }

        let request = self.get(id).await?;
        self.request_settled(&request).await;

        Ok(request)
    }

    /// The requester takes it back.
    pub async fn cancel(&self, request: &RemoteRequest) -> DomainResult<()> {
        let now = self.ports.clock.now();
        let id = request.id;

        if !self.ports.requests.settle_remote_request(id, RequestStatus::Cancelled, now, request.expires_at).await? {
            return Err(DomainError::Conflict("this request is not waiting for an answer any more".into()));
        }

        self.request_settled(&self.get(id).await?).await;

        Ok(())
    }

    /// Uses an approval for `session`. Only one caller ever gets `true`.
    pub async fn take(&self, id: RemoteRequestId, session: &str) -> DomainResult<bool> {
        self.ports.requests.use_remote_request(id, session, self.ports.clock.now()).await
    }

    /// Ends the requests whose time passed and returns them.
    pub async fn sweep(&self) -> DomainResult<Vec<RemoteRequest>> {
        let ended = self.ports.requests.expire_remote_requests(self.ports.clock.now()).await?;

        for r in &ended {
            self.request_settled(r).await;
        }

        Ok(ended)
    }

    /// Ends requests in time, until the server stops.
    pub async fn run(self: Arc<Self>, mut shutdown: tokio::sync::watch::Receiver<bool>) {
        let mut tick = tokio::time::interval(SWEEP);

        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = shutdown.changed() => break,
            }

            if let Err(e) = self.sweep().await {
                tracing::warn!(error = %e, "ending old requests for approval failed");
            }
        }
    }

    pub async fn list(&self, filter: &RequestFilter) -> DomainResult<Vec<RemoteRequest>> {
        self.ports.requests.remote_requests(filter).await
    }

    /// Notes that somebody went past the approvals, before they do.
    pub async fn broke_glass(&self, entry: &BreakGlass) -> DomainResult<()> {
        self.ports.requests.add_break_glass(entry).await?;
        let what = described(entry.kind, &entry.account);
        let about = About {
            event: RemoteEvent::BreakGlass,
            key: entry.session.clone(),
            workspace: entry.workspace_id,
            server: Some(entry.server_id),
            user: entry.user_id,
        };
        self.tell(&about, &format!("used break-glass for {what}")).await;

        Ok(())
    }

    /// Closes a break-glass entry. Whoever used it, or owns the service
    /// account that did, cannot.
    pub async fn review(&self, session: &str, by: UserId, note: &str) -> DomainResult<BreakGlass> {
        let gone = || DomainError::NotFound("break-glass entry".into());
        let entry = self.ports.requests.get_break_glass(session).await?.ok_or_else(gone)?;
        let account = self.ports.groups.get_service_account(entry.user_id).await?;

        if entry.user_id == by || account.is_some_and(|a| a.owner_id == by) {
            return Err(DomainError::Denied("somebody else must review this".into()));
        }

        if self.ports.groups.get_service_account(by).await?.is_some() {
            return Err(DomainError::Denied(NotYours::ServiceAccount.as_str().into()));
        }

        let note = checked_reason(note)?;

        if !self.ports.requests.review_break_glass(session, by, &note, self.ports.clock.now()).await? {
            return Err(DomainError::Conflict("this was reviewed already".into()));
        }

        self.settled(RemoteEvent::BreakGlass, entry.workspace_id, session, "reviewed").await;

        self.ports.requests.get_break_glass(session).await?.ok_or_else(gone)
    }
}

/// How a request reads in a message: "a command as `root`".
fn described(kind: RequestKind, account: &str) -> String {
    match kind {
        RequestKind::Command => format!("a command as `{account}`"),
        RequestKind::Shell => format!("a shell as `{account}`"),
        RequestKind::Container => "a shell in a container".to_owned(),
        RequestKind::Extension => "more time after an access window".to_owned(),
    }
}
