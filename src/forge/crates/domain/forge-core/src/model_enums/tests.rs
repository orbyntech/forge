use super::*;

/// The stored and serialised names of an instance role do not change.
#[test]
fn instance_roles_keep_their_names() {
    for (role, name) in [(InstanceRole::Active, "active"), (InstanceRole::Standby, "standby")] {
        assert_eq!(role.as_str(), name);
        assert_eq!(serde_json::to_value(role).unwrap(), serde_json::json!(name));
        assert_eq!(name.parse::<InstanceRole>().unwrap(), role);
    }

    assert!("primary".parse::<InstanceRole>().is_err());
}

/// Instance statuses keep their stored and serialised names, and a name
/// this version does not know survives a read and a write unchanged.
#[test]
fn instance_statuses_keep_their_names() {
    let known = [
        (InstanceStatus::Pending, "pending"),
        (InstanceStatus::Deploying, "deploying"),
        (InstanceStatus::Removing, "removing"),
        (InstanceStatus::Starting, "starting"),
        (InstanceStatus::Stopping, "stopping"),
        (InstanceStatus::Restarting, "restarting"),
        (InstanceStatus::Deployed, "deployed"),
        (InstanceStatus::Failed, "failed"),
        (InstanceStatus::Drifted, "drifted"),
        (InstanceStatus::Stranded, "stranded"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<InstanceStatus>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(InstanceStatus::from_name(name), status);
    }

    let old = InstanceStatus::from_name("paused");
    assert_eq!(old, InstanceStatus::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// Installation statuses keep their stored and serialised names, and a name
/// this version does not know survives a read and a write unchanged.
#[test]
fn installation_statuses_keep_their_names() {
    let known = [
        (InstallationStatus::Pending, "pending"),
        (InstallationStatus::Installing, "installing"),
        (InstallationStatus::Removing, "removing"),
        (InstallationStatus::Starting, "starting"),
        (InstallationStatus::Stopping, "stopping"),
        (InstallationStatus::Restarting, "restarting"),
        (InstallationStatus::Updating, "updating"),
        (InstallationStatus::Checking, "checking"),
        (InstallationStatus::Installed, "installed"),
        (InstallationStatus::Failed, "failed"),
        (InstallationStatus::Missing, "missing"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<InstallationStatus>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(InstallationStatus::from_name(name), status);
    }

    let old = InstallationStatus::from_name("paused");
    assert_eq!(old, InstallationStatus::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// ApprovalStatus values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn approval_status_names_are_kept() {
    let known = [
        (ApprovalStatus::Pending, "pending"),
        (ApprovalStatus::Approved, "approved"),
        (ApprovalStatus::Executed, "executed"),
        (ApprovalStatus::Failed, "failed"),
        (ApprovalStatus::Denied, "denied"),
        (ApprovalStatus::Expired, "expired"),
        (ApprovalStatus::Cancelled, "cancelled"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<ApprovalStatus>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(ApprovalStatus::from_name(name), status);
    }

    let old = ApprovalStatus::from_name("paused");
    assert_eq!(old, ApprovalStatus::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// JobStepStatus values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn job_step_status_names_are_kept() {
    let known = [
        (JobStepStatus::Running, "running"),
        (JobStepStatus::Succeeded, "succeeded"),
        (JobStepStatus::Failed, "failed"),
        (JobStepStatus::Retrying, "retrying"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<JobStepStatus>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(JobStepStatus::from_name(name), status);
    }

    let old = JobStepStatus::from_name("paused");
    assert_eq!(old, JobStepStatus::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}
