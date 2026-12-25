//! A watched tag on a service that follows its release strategy (D-313).

use forge_core::Principal;
use forge_core::deploy::DeploymentKind;
use forge_core::model::Service;

use super::{ApprovedBy, RedeployError, Redeployed, TagWatchPorts};
use crate::deploy::Starter;
use crate::deploy::approvals::Privileged;
use crate::deploy::strategy::ImageChange;
use crate::privileged_approval::ApprovalRules;

/// Rolls out `app` at `digest` as `by`, or as whoever approved its
/// privileged settings.
pub(super) async fn roll_out(
    state: &TagWatchPorts,
    app: &Service,
    by: &Principal,
    digest: &str,
) -> Result<Redeployed, RedeployError> {
    let p = state.deploy.prepare_current(app, &ImageChange::Digest(digest.to_owned()), by).await?;

    if !state.deploy.strategy_setting(app.id).await?.allow_name_change
        && let Some(uses) = state.deploy.name_uses(&p).await?
    {
        // Whoever reads the watch's state may not see those services.
        return Err(RedeployError::Spec(uses.refusal(|_| false)));
    }

    let rules = ApprovalRules {
        mfa_required: state.mfa_policy.required(),
        max_age: state.approval_max_age,
        now: state.clock.now(),
    };
    let own =
        Starter { principal: by.clone(), context: forge_core::AuthzContext::default(), privileged_mounts: vec![] };

    let (who, approved_by) = match state.deploy.privileged(&p, &rules).await? {
        Privileged::None => (own, Vec::new()),
        Privileged::Approved { starter, approved_by } => (starter, approved_by),
        Privileged::Unapproved(mounts) => return Err(RedeployError::NotApproved(mounts.join(", "))),
    };

    let d = state.deploy.start(p, DeploymentKind::Apply, &who, &state.jobs).await?;

    Ok(Redeployed {
        jobs: d.job_id.into_iter().collect(),
        approved_by: approved_by
            .into_iter()
            .map(|(job, by, server_id)| ApprovedBy { job, by: by.to_string(), server_id })
            .collect(),
        rollout: true,
    })
}
