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

/// Runtimes keep their stored and serialised names, a stored service
/// runtime reads back as the same runtime, and a name this version does not
/// know survives a read and a write unchanged.
#[test]
fn runtime_names_are_kept() {
    for (runtime, name) in [(Runtime::Systemd, "systemd"), (Runtime::Container, "container")] {
        assert_eq!(runtime.as_str(), name);
        assert_eq!(serde_json::to_value(runtime).unwrap(), serde_json::json!(name));
        assert_eq!(Runtime::parse(name), Some(runtime));

        let stored = ServiceRuntime::from_name(name);
        assert_eq!(stored, ServiceRuntime::Known(runtime));
        assert_eq!(stored, runtime);
        assert_eq!(serde_json::to_value(&stored).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<ServiceRuntime>(serde_json::json!(name)).unwrap(), stored);
    }

    let part = ServiceRuntime::from_name("compose-service");
    assert_eq!(part, ServiceRuntime::ComposeService);
    assert_eq!(part.known(), None);
    assert_eq!(serde_json::to_value(&part).unwrap(), serde_json::json!("compose-service"));

    let old = ServiceRuntime::from_name("service");
    assert_eq!(old, ServiceRuntime::Other("service".into()));
    assert_eq!(old.known(), None);
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("service"));
}

/// StackNodeStatus values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn stack_node_status_names_are_kept() {
    let known = [
        (StackNodeStatus::Pending, "pending"),
        (StackNodeStatus::Deploying, "deploying"),
        (StackNodeStatus::Deployed, "deployed"),
        (StackNodeStatus::Failed, "failed"),
        (StackNodeStatus::Removing, "removing"),
        (StackNodeStatus::Stopping, "stopping"),
        (StackNodeStatus::Starting, "starting"),
        (StackNodeStatus::Pulling, "pulling"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<StackNodeStatus>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(StackNodeStatus::from_name(name), status);
    }

    let old = StackNodeStatus::from_name("paused");
    assert_eq!(old, StackNodeStatus::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// StackJobOp values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn stack_job_op_names_are_kept() {
    let known = [
        (StackJobOp::Deploy, "deploy"),
        (StackJobOp::Service, "service"),
        (StackJobOp::Down, "down"),
        (StackJobOp::Ps, "ps"),
        (StackJobOp::Logs, "logs"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<StackJobOp>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(StackJobOp::from_name(name), status);
    }

    let old = StackJobOp::from_name("paused");
    assert_eq!(old, StackJobOp::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// StackServiceAction values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn stack_service_action_names_are_kept() {
    let known = [
        (StackServiceAction::None, ""),
        (StackServiceAction::Start, "start"),
        (StackServiceAction::Stop, "stop"),
        (StackServiceAction::Restart, "restart"),
        (StackServiceAction::Pull, "pull"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<StackServiceAction>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(StackServiceAction::from_name(name), status);
    }

    let old = StackServiceAction::from_name("paused");
    assert_eq!(old, StackServiceAction::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// SlotState values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn slot_state_names_are_kept() {
    let known = [
        (SlotState::Starting, "starting"),
        (SlotState::Started, "started"),
        (SlotState::Ready, "ready"),
        (SlotState::Failed, "failed"),
        (SlotState::Stopped, "stopped"),
    ];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<SlotState>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(SlotState::from_name(name), status);
    }

    let old = SlotState::from_name("paused");
    assert_eq!(old, SlotState::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// UpdatePolicy values keep their stored and serialised names, and a name this
/// version does not know survives a read and a write unchanged.
#[test]
fn update_policy_names_are_kept() {
    let known = [(UpdatePolicy::Notify, "notify"), (UpdatePolicy::AutoPatch, "auto_patch")];

    for (status, name) in known {
        assert_eq!(status.as_str(), name);
        assert_eq!(serde_json::to_value(&status).unwrap(), serde_json::json!(name));
        assert_eq!(serde_json::from_value::<UpdatePolicy>(serde_json::json!(name)).unwrap(), status);
        assert_eq!(UpdatePolicy::from_name(name), status);
    }

    let old = UpdatePolicy::from_name("paused");
    assert_eq!(old, UpdatePolicy::Other("paused".into()));
    assert_eq!(serde_json::to_value(&old).unwrap(), serde_json::json!("paused"));
}

/// Project colours keep their stored and serialised names, and a name
/// outside the palette is refused.
#[test]
fn project_colors_keep_their_names() {
    let names = ["blue", "teal", "green", "violet", "indigo", "orange", "amber", "red"];

    for (color, name) in ProjectColor::ALL.into_iter().zip(names) {
        assert_eq!(color.as_str(), name);
        assert_eq!(serde_json::to_value(color).unwrap(), serde_json::json!(name));
        assert_eq!(name.parse::<ProjectColor>().unwrap(), color);
    }

    assert!("pink".parse::<ProjectColor>().is_err());
    assert!(serde_json::from_value::<ProjectColor>(serde_json::json!("Blue")).is_err());
}
