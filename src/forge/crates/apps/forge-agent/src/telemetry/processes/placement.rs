//! Where a process runs: its container or its systemd unit, from
//! `/proc/<pid>/cgroup`, which every user may read.

/// A process's container and systemd unit, as far as they are known.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Placement {
    /// The container's full id.
    pub(super) container: Option<String>,
    /// A systemd service or scope, such as `nginx.service`. Not given for a
    /// process in a container.
    pub(super) unit: Option<String>,
}

/// Reads a process's placement. Empty when it ended or cannot be read, and
/// on systems without cgroups.
pub(super) fn placement(pid: u32) -> Placement {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string(format!("/proc/{pid}/cgroup")).map_or_else(|_| Placement::default(), |s| parse(&s))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        Placement::default()
    }
}

/// The outermost container, else the first service or scope, of the cgroup
/// paths (`<id>:<controllers>:<path>`, one line per hierarchy).
#[cfg(any(target_os = "linux", test))]
fn parse(cgroup: &str) -> Placement {
    let segments = || cgroup.lines().filter_map(|l| l.splitn(3, ':').nth(2)).flat_map(|p| p.split('/'));

    if let Some(id) = segments().find_map(container_id) {
        return Placement { container: Some(id.to_owned()), unit: None };
    }

    let unit = segments().find(|s| {
        std::path::Path::new(s).extension().is_some_and(|e| e == "service" || e == "scope") && *s != "init.scope"
    });

    Placement { container: None, unit: unit.map(str::to_owned) }
}

/// The container id in one path segment: `<id>`, `docker-<id>.scope`,
/// `cri-containerd-<id>.scope` and the like.
#[cfg(any(target_os = "linux", test))]
fn container_id(segment: &str) -> Option<&str> {
    let s = segment.strip_suffix(".scope").unwrap_or(segment);
    let id = s.rsplit('-').next()?;

    (id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn unit(cgroup: &str) -> Option<String> {
        parse(cgroup).unit
    }

    #[test]
    fn a_container_is_found_with_every_cgroup_driver() {
        let inner = ID.replace('0', "f");

        for path in [
            format!("0::/system.slice/docker-{ID}.scope\n"),
            format!("0::/system.slice/docker-{ID}.scope/init"),
            format!("0::/docker/{ID}"),
            format!("0::/kubepods.slice/kubepods-besteffort.slice/kubepods-pod12.slice/cri-containerd-{ID}.scope"),
            format!("0::/system.slice/docker-{ID}.scope/docker/{inner}"),
            format!("12:pids:/docker/{ID}\n1:name=systemd:/docker/{ID}\n0::/"),
        ] {
            let got = parse(&path);
            assert_eq!(got.container.as_deref(), Some(ID), "{path}");
            assert_eq!(got.unit, None, "{path}");
        }
    }

    #[test]
    fn a_unit_is_the_outermost_service_or_scope() {
        assert_eq!(unit("0::/system.slice/nginx.service").as_deref(), Some("nginx.service"));
        assert_eq!(unit("0::/system.slice/systemd-udevd.service/udev").as_deref(), Some("systemd-udevd.service"));
        assert_eq!(
            unit("0::/system.slice/system-getty.slice/getty@tty1.service").as_deref(),
            Some("getty@tty1.service")
        );
        assert_eq!(unit("0::/user.slice/user-1000.slice/session-3.scope").as_deref(), Some("session-3.scope"));
        assert_eq!(
            unit("0::/user.slice/user-1000.slice/user@1000.service/session.slice/pipewire.service").as_deref(),
            Some("user@1000.service")
        );
        assert_eq!(
            unit("4:memory:/system.slice/cron.service\n0::/system.slice/cron.service").as_deref(),
            Some("cron.service")
        );
    }

    #[test]
    fn no_place_is_not_an_error() {
        for text in ["", "0::/", "0::/init.scope", "garbage", "0::/system.slice", "0::/docker/0123"] {
            assert_eq!(parse(text), Placement::default(), "{text}");
        }
    }
}
