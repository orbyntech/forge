use super::*;
use crate::error::seen;

fn io_err() -> io::Error {
    io::Error::from_raw_os_error(2)
}

/// The variants every target has.
fn common_cases() -> Vec<(AppsError, &'static str, String)> {
    let gone = io_err().to_string();
    let s = String::from;

    vec![
        (AppsError::Io(io_err()), "Io", gone),
        (AppsError::Agent(AgentError::tool("Docker: conflict")), "Tool", s("Docker: conflict")),
        (AppsError::Agent(AgentError::not_found("no such image")), "NotFound", s("no such image")),
    ]
}

/// The Unix-only variants: the runner, Docker resources and secret files.
#[cfg(unix)]
fn unix_cases() -> Vec<(AppsError, &'static str, String)> {
    let gone = io_err().to_string();
    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let bad_json = json().to_string();
    let s = String::from;
    let tool = |out: &str| Box::new(AppsError::CommandFailed { command: s("runuser -u app"), output: out.to_owned() });
    let errno = rustix::io::Errno::ACCESS;
    let later = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
    let clock = std::time::UNIX_EPOCH.duration_since(later).unwrap_err();
    let clock_text = clock.to_string();

    vec![
        (AppsError::Rejected(s("invalid name")), "Invalid", s("invalid name")),
        (AppsError::Spawn { program: s("getent"), source: io_err() }, "IoAt", format!("getent: {gone}")),
        (
            AppsError::CommandFailed { command: s("systemctl start x.service"), output: s("failed") },
            "Tool",
            s("systemctl start x.service: failed"),
        ),
        (AppsError::File { path: s("/srv/forge"), source: io_err() }, "IoAt", format!("/srv/forge: {gone}")),
        (
            AppsError::AccountClaimed { environment: s("prod"), app: s("api"), accounts: s("prod-api, fa-api-1") },
            "Exists",
            s(
                "more than one account claims to be prod-api's (prod-api, fa-api-1); remove the one Forge did not create",
            ),
        ),
        (
            AppsError::NamesTaken { app: s("prod-api"), names: s("prod-api, prod-api-2") },
            "Exists",
            s("the account names for prod-api (prod-api, prod-api-2) belong to accounts Orbyn Forge did not create; \
               rename or remove them"),
        ),
        (
            AppsError::ContainerNameTaken { name: s("forge-app-a-b-c"), owner: s("the Forge service a/b-c") },
            "Exists",
            s("the container name forge-app-a-b-c is taken on this node by the Forge service a/b-c, which Forge left \
               alone; rename or remove that container, or rename this service"),
        ),
        (
            AppsError::NoAccount { environment: s("prod"), app: s("api") },
            "NotFound",
            s("prod/api has no account on this node yet; deploy the app first"),
        ),
        (
            AppsError::HomeMissing { home: s("/srv/forge/apps/prod/api"), name: s("prod-api") },
            "NotFound",
            s("/srv/forge/apps/prod/api is missing or not prod-api's folder; deploy the app again"),
        ),
        (
            AppsError::StoreNotOwn { dir: s("/var/lib/forge-app-store/prod/api") },
            "Denied",
            s("/var/lib/forge-app-store/prod/api is not the app's own folder; remove it and try again"),
        ),
        (AppsError::NoSuchAccount { user: s("prod-api") }, "NotFound", s("account prod-api not found")),
        (AppsError::AccountMissing, "NotFound", s("the app's account is missing; deploy the app again")),
        (AppsError::Launcher { at: s("bin"), errno }, "Failed", format!("bin: {errno}")),
        (AppsError::LauncherWrite { at: s("run.sh.tmp"), source: io_err() }, "Failed", format!("run.sh.tmp: {gone}")),
        (
            AppsError::LinkedForgeDir { path: s("/h/.forge") },
            "Denied",
            s("/h/.forge is a symlink or not a directory; remove it and deploy again"),
        ),
        (
            AppsError::ForgeDirNotRoot { path: s("/h/.forge") },
            "Denied",
            s("/h/.forge is not owned by root; remove it and deploy again"),
        ),
        (AppsError::NoLauncherDir, "Failed", s("the launcher folder could not be created")),
        (
            AppsError::NoSystemd { unit: s("nginx.service") },
            "Unsupported",
            s("nginx.service is a systemd unit, but this node does not run systemd"),
        ),
        (
            AppsError::AdoptedUnit { unit: s("nginx.service") },
            "Invalid",
            s("this service adopts nginx.service, which Forge does not manage; start, stop or restart it instead"),
        ),
        (AppsError::UnknownAction { action: s("bogus") }, "Invalid", s("unknown action `bogus`")),
        (AppsError::NotForRuntime { action: s("probe") }, "Invalid", s("`probe` does not apply to this runtime")),
        (AppsError::NoRunuser, "Unsupported", s("runuser (util-linux) is not installed")),
        (AppsError::TimedOut, "Failed", s("timed out")),
        (AppsError::ImageNotStaged, "Invalid", s("an image is not fetched into a folder")),
        (
            AppsError::GitFetch { commit: s("abc"), source: tool("no route") },
            "Tool",
            s("git fetch abc failed (is git installed and the commit reachable?): runuser -u app: no route"),
        ),
        (AppsError::WrongCommit { head: s("def"), commit: s("abc") }, "Tool", s("checked out def instead of abc")),
        (
            AppsError::Download(tool("curl: (22) 404")),
            "Failed",
            s("download failed (archives are limited to 2 GiB): runuser -u app: curl: (22) 404"),
        ),
        (AppsError::UnreadableArchive(io_err()), "Failed", format!("cannot read the downloaded archive: {gone}")),
        (
            AppsError::ChecksumMismatch { got: s("aa"), want: s("bb") },
            "Denied",
            s("the archive's SHA-256 is aa, not bb: refused"),
        ),
        (
            AppsError::Unzip(tool("not found")),
            "Tool",
            s("unzip failed (is unzip installed?): runuser -u app: not found"),
        ),
        (AppsError::UnknownArchive, "Failed", s("unknown archive type")),
        (AppsError::StripNeedsOneFolder, "Invalid", s("stripComponents needs one top folder in the zip")),
        (
            AppsError::PullCredentialsRefused {
                host: s("ghcr.io"),
                from: s("ghcr.io/a/b"),
                tag: s("1"),
                docker: s("x"),
            },
            "Denied",
            s("the registry ghcr.io refused the credentials Forge has for it while pulling ghcr.io/a/b:1; check the \
               registry for ghcr.io in Forge (Settings > Registries): its user name, and a token that may read this \
               image (x)"),
        ),
        (
            AppsError::ImageNotFound { image: s("ghcr.io/a/b:1") },
            "Tool",
            s("the registry has no image ghcr.io/a/b:1, and the node does not have it either; check the tag. The \
               running copy was left alone"),
        ),
        (
            AppsError::PullRefused { host: s("ghcr.io"), from: s("ghcr.io/a/b"), tag: s("1"), docker: s("x") },
            "Denied",
            s("the registry ghcr.io refused to pull ghcr.io/a/b:1 without credentials (or the image does not \
               exist); for a private image add a registry for ghcr.io in Forge (Settings > Registries, or forge \
               registries add) and deploy again (x)"),
        ),
        (
            AppsError::PullRetries { from: s("nginx"), tag: s("1"), last: s("timeout") },
            "Tool",
            s("pulling nginx:1 failed three times: timeout"),
        ),
        (
            AppsError::VolumeRefused { volume: s("/etc:/x"), why: s("a system path") },
            "Denied",
            s("volume `/etc:/x` is not allowed: a system path"),
        ),
        (
            AppsError::VolumeResolves { volume: s("/srv/l:/x"), real: s("/etc"), why: s("a system path") },
            "Denied",
            s("volume `/srv/l:/x` resolves to /etc: a system path"),
        ),
        (AppsError::HostPath { path: s("/srv/d"), source: io_err() }, "Failed", format!("/srv/d: {gone}")),
        (
            AppsError::NetworkConnect { net: s("backend"), source: AgentError::not_found("Docker: no such network") },
            "Failed",
            s("network `backend`: Docker: no such network"),
        ),
        (AppsError::ContainerNotFound, "NotFound", s("container not found")),
        (AppsError::SecretFile { path: s("/run/s/db"), source: io_err() }, "Failed", format!("/run/s/db: {gone}")),
        (
            AppsError::NotAFolder { dir: s("/run/s") },
            "Invalid",
            s("/run/s is not a folder; remove it and deploy again"),
        ),
        (AppsError::NetworkProtected { name: s("bridge") }, "Failed", s("network `bridge` belongs to Docker or Forge")),
        (
            AppsError::ContainerManaged { name: s("web") },
            "Failed",
            s("container `web` is managed by Forge; change its networks through its service"),
        ),
        (AppsError::VolumeManaged { name: s("forge-x") }, "Failed", s("volume `forge-x` belongs to Forge")),
        (
            AppsError::ImageInUse { id: s("sha256:1") },
            "Failed",
            s("image `sha256:1` is used by containers Forge manages"),
        ),
        (AppsError::BadSubnet, "Invalid", s("invalid subnet")),
        (AppsError::Routes(io_err()), "Failed", format!("reading the node's routes: {gone}")),
        (
            AppsError::RouteOverlap { cidr: s("10.0.0.0/16"), ip: "10.0.2.0".parse().unwrap(), len: 24 },
            "Failed",
            s("10.0.0.0/16 overlaps the node's route 10.0.2.0/24"),
        ),
        (AppsError::DockerStream { error: s("manifest unknown") }, "Failed", s("Docker: manifest unknown")),
        (AppsError::Clock(clock), "Failed", clock_text),
        (AppsError::Json(json()), "Json", bad_json),
    ]
}

/// The Windows-only variants: recipes.
#[cfg(windows)]
fn windows_cases() -> Vec<(AppsError, &'static str, String)> {
    let gone = io_err().to_string();
    let s = String::from;

    vec![
        (AppsError::NotOnWindows { package: s("Caddy") }, "Unsupported", s("Caddy is not available on Windows")),
        (
            AppsError::RecipeFile { path: s("C:\\t\\r.ps1"), source: io_err() },
            "Failed",
            format!("cannot write the recipe to C:\\t\\r.ps1: {gone}"),
        ),
    ]
}

/// Every variant reaches the control plane with the kind and text the
/// agent reported before the feature had its own type.
#[test]
fn each_variant_keeps_its_kind_and_text() {
    let mut cases = common_cases();

    #[cfg(unix)]
    cases.extend(unix_cases());
    #[cfg(windows)]
    cases.extend(windows_cases());

    for (e, kind, text) in cases {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(e), (kind, text));
    }
}

/// A panicked blocking task passes through as the agent's join error, and
/// a stopped archive hash keeps its own text.
#[cfg(unix)]
#[tokio::test]
async fn join_errors_keep_their_kind_and_text() {
    let join = tokio::task::spawn_blocking(|| panic!("boom")).await.unwrap_err();
    let text = join.to_string();
    assert_eq!(seen(AppsError::from(join)), ("Join", text));

    let stopped = tokio::task::spawn_blocking(|| panic!("boom")).await.unwrap_err();
    let text = format!("hashing the archive stopped: {stopped}");
    assert_eq!(seen(AppsError::HashStopped(stopped)), ("Failed", text));
}
