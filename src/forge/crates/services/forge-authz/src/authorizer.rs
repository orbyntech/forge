use std::sync::Arc;

use async_trait::async_trait;
use forge_core::access_windows::AccessTimes;
use forge_core::ports::{Authorizer, ResourceResolver};
use forge_core::{AccessRequest, Action, DomainError, DomainResult, EntityRef, Principal, ResourceRef, Timestamp};

use crate::engine::{AuthzError, PolicyEngine};

/// Policy id of the step-up MFA guardrail (`policies/guardrails.cedar`).
const MFA_GUARD: &str = "guard:sensitive-requires-mfa";

/// [`Authorizer`] backed by Cedar. Resolves the resource's ancestry through
/// the injected [`ResourceResolver`], then evaluates.
#[derive(Debug, Clone)]
pub struct CedarAuthorizer {
    engine: Arc<PolicyEngine>,
    resolver: Arc<dyn ResourceResolver>,
}

impl CedarAuthorizer {
    /// Creates an authorizer over `engine` that resolves resources with `resolver`.
    #[must_use]
    pub fn new(engine: Arc<PolicyEngine>, resolver: Arc<dyn ResourceResolver>) -> Self {
        Self { engine, resolver }
    }

    /// The policy engine behind this authorizer.
    #[must_use]
    pub fn engine(&self) -> &Arc<PolicyEngine> {
        &self.engine
    }
}

#[async_trait]
impl Authorizer for CedarAuthorizer {
    async fn authorize(&self, request: &AccessRequest) -> DomainResult<()> {
        let resource = self.resolver.resolve(&request.resource).await?;
        self.decide(request, &resource)
    }

    async fn is_allowed_many(&self, requests: &[AccessRequest]) -> Vec<bool> {
        let entities: Vec<EntityRef> = requests.iter().map(|r| r.resource.clone()).collect();
        let resolved = self.resolver.resolve_many(&entities).await;
        let uniform = requests
            .windows(2)
            .all(|w| w[0].principal == w[1].principal && w[0].action == w[1].action && w[0].context == w[1].context);

        if uniform && let Some(first) = requests.first() {
            let found: Vec<ResourceRef> = resolved.iter().filter_map(|r| r.as_ref().ok()).cloned().collect();

            // When the shared evaluation fails, each row is decided on its
            // own below, so one bad row cannot change the others' answers.
            if let Ok(decisions) = self.engine.evaluate_many(&first.principal, first.action, &found, first.context) {
                let mut decisions = decisions.into_iter();

                // A row that did not resolve is denied, in its place.
                return resolved.iter().map(|r| r.is_ok() && decisions.next().is_some_and(|d| d.allowed)).collect();
            }
        }

        requests.iter().zip(resolved).map(|(r, res)| res.and_then(|res| self.decide(r, &res)).is_ok()).collect()
    }

    async fn holds_over(&self, requests: &[AccessRequest]) -> Vec<bool> {
        let entities: Vec<EntityRef> = requests.iter().map(|r| r.resource.clone()).collect();
        let resolved = self.resolver.resolve_many(&entities).await;

        requests
            .iter()
            .zip(resolved)
            .map(|(r, res)| {
                res.ok().is_some_and(|res| {
                    self.engine.holds_over(&r.principal, r.action, &res, r.context).is_ok_and(|d| d.allowed)
                })
            })
            .collect()
    }

    async fn holds_over_at(
        &self,
        principal: Principal,
        actions: &[Action],
        resource: &EntityRef,
        at: Timestamp,
    ) -> DomainResult<Vec<bool>> {
        let resource = self.resolver.resolve(resource).await?;

        self.engine.holds_over_at(&principal, actions, &resource, at).map_err(DomainError::internal)
    }

    async fn access_times(&self, request: &AccessRequest) -> DomainResult<AccessTimes> {
        let resource = self.resolver.resolve(&request.resource).await?;

        self.engine.access_times(&request.principal, request.action, &resource).map_err(DomainError::internal)
    }
}

impl CedarAuthorizer {
    /// What to tell somebody whose access would begin later: the window that
    /// opens first.
    fn closed_window(&self, request: &AccessRequest, resource: &ResourceRef) -> Option<String> {
        let times = match self.engine.access_times(&request.principal, request.action, resource) {
            Ok(t) => t,
            Err(e) => {
                // The denial stands; only the hint is missing.
                tracing::warn!(error = %e, "the access windows behind a denial could not be read");
                return None;
            }
        };

        times.closed.into_iter().min_by_key(|c| c.next.map_or(i64::MAX, |o| o.from.0)).map(|c| c.text)
    }

    /// The decision for an already-resolved resource.
    fn decide(&self, request: &AccessRequest, resource: &ResourceRef) -> DomainResult<()> {
        let resource = resource.clone();
        let decision = match self.engine.evaluate(&request.principal, request.action, &resource, request.context) {
            Ok(d) => d,
            // A request that does not fit the schema (wrong resource type for
            // the action, invalid hierarchy) is denied, never an internal error.
            Err(AuthzError::Request(msg)) => {
                tracing::info!(action = %request.action, resource = %request.resource, %msg, "authorization request rejected by schema");
                return Err(DomainError::Denied(format!("{} on {}", request.action, request.resource)));
            }
            Err(e) => return Err(DomainError::internal(e)),
        };

        if decision.allowed {
            Ok(())
        } else {
            tracing::info!(
                principal = %request.principal,
                action = %request.action,
                resource = %request.resource,
                errors = ?decision.errors,
                "authorization denied"
            );

            if decision.reasons.iter().any(|r| r == crate::INACTIVE_GUARD) {
                return Err(DomainError::Denied(format!(
                    "{} on {}: the account is disabled or deleted",
                    request.action, request.resource
                )));
            }

            if decision.reasons.iter().any(|r| r == MFA_GUARD) {
                // The role allows it; only the step-up is missing. Say so,
                // so clients can ask for a code instead of showing a denial.
                return Err(DomainError::StepUpRequired(format!("{} needs an MFA-verified sign-in", request.action)));
            }

            let mut why = format!("{} on {}", request.action, request.resource);

            if let Some(text) = self.closed_window(request, &resource) {
                why = format!("{why}: {text}");
            }

            Err(DomainError::Denied(why))
        }
    }
}
