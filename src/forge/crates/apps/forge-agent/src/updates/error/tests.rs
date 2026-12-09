use super::*;
use crate::error::seen;

/// Every variant.
fn cases() -> Vec<(UpdatesError, &'static str, Option<RefusalCode>, String)> {
    let io_err = || io::Error::from_raw_os_error(2);
    let gone = io_err().to_string();
    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let bad_json = json().to_string();
    let s = String::from;
    let not_http = "download base must be an http(s) URL without a query";
    let no_systemd = "self-update needs systemd on this node; reinstall the agent instead";
    let busy = Some(RefusalCode::Busy);
    let unsupported = Some(RefusalCode::Unsupported);
    let mismatch = "the new forge-agent reports `forge-agent 1.0.0`, expected 2.0.0: nothing was installed";

    let cases = vec![
        (UpdatesError::BadChecksums, "Invalid", None, s("invalid checksums")),
        (UpdatesError::UnsupportedArch, "Unsupported", None, s("unsupported architecture")),
        (UpdatesError::BadVersion, "Invalid", None, s("invalid version")),
        (UpdatesError::BadDownloadBase, "Invalid", None, s("invalid download base")),
        (UpdatesError::DownloadBaseNotHttp, "Invalid", None, s(not_http)),
        (UpdatesError::NoSystemd, "Unsupported", unsupported, s(no_systemd)),
        (UpdatesError::NoCurl, "Unsupported", unsupported, s("self-update needs curl on this node; install curl")),
        (UpdatesError::Busy, "Busy", busy, s("another agent update is running on this node")),
        (
            UpdatesError::Downgrade { version: s("1.0.0"), current: "2.0.0" },
            "Denied",
            Some(RefusalCode::Downgrade),
            s("1.0.0 is older than 2.0.0: not installed without allow_downgrade"),
        ),
        (UpdatesError::Curl(io_err()), "Failed", None, format!("curl: {gone}")),
        (
            UpdatesError::DownloadFailed { stderr: s("curl: (22) 404") },
            "Failed",
            None,
            s("download failed: curl: (22) 404"),
        ),
        (UpdatesError::ChecksumMismatch, "Failed", None, s("checksum mismatch: nothing was installed")),
        (UpdatesError::DryRun(io_err()), "Failed", None, format!("dry run: {gone}")),
        (
            UpdatesError::DryRunTimedOut { bin: s("/s/forge-agent") },
            "Failed",
            None,
            s("dry run: /s/forge-agent did not answer within 30s"),
        ),
        (
            UpdatesError::WrongVersion { name: s("forge-agent"), reported: s("forge-agent 1.0.0"), want: s("2.0.0") },
            "Failed",
            None,
            s(mismatch),
        ),
        (
            UpdatesError::CopyMismatch { new: s("/b/forge-agent.new") },
            "Failed",
            None,
            s("/b/forge-agent.new: the copy does not match the checksum"),
        ),
        (
            UpdatesError::Backup { dst: s("/b/forge-agent"), source: io_err() },
            "Failed",
            None,
            format!("backup /b/forge-agent: {gone}"),
        ),
        (
            UpdatesError::File { path: s("/s/update.lock"), source: io_err() },
            "IoAt",
            None,
            format!("/s/update.lock: {gone}"),
        ),
        (UpdatesError::NotADirectory { dir: s("/s") }, "Denied", None, s("/s is not a directory")),
        (UpdatesError::NotOwnedByRoot { dir: s("/s") }, "Denied", None, s("/s is not owned by root")),
        (UpdatesError::NoRandomness, "Failed", None, s("no randomness for a temporary name")),
        (UpdatesError::RestartSpawn(io_err()), "Failed", None, format!("systemd-run: {gone}")),
        (UpdatesError::RestartFailed { stderr: s("denied") }, "Tool", None, s("systemd-run failed: denied")),
        (UpdatesError::Io(io_err()), "Io", None, gone.clone()),
        (UpdatesError::Json(json()), "Json", None, bad_json),
        (UpdatesError::Agent(AgentError::denied("/s is not a directory")), "Denied", None, s("/s is not a directory")),
    ];

    #[cfg(unix)]
    let cases = {
        use std::os::unix::process::ExitStatusExt as _;

        let mut all = cases;
        all.push((
            UpdatesError::DryRunFailed { bin: s("/s/forge-agent"), status: ExitStatus::from_raw(3 << 8) },
            "Failed",
            None,
            s("dry run: /s/forge-agent exited with exit status: 3"),
        ));

        all
    };

    cases
}

/// Every variant reaches the control plane with the kind and text the
/// agent reported before the feature had its own type.
#[test]
fn each_variant_keeps_its_kind_and_text() {
    for (e, kind, _, text) in cases() {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(e), (kind, text));
    }
}

/// Every variant reaches the helper's answer with the refusal code and
/// text `apply` sent before.
#[test]
fn each_variant_keeps_its_refusal_code() {
    for (e, _, code, text) in cases() {
        let c = CommandError::from(e);

        assert_eq!((c.code, c.message), (code, text));
    }
}
