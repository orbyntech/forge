//! The apps feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type, and
//! `From<AppsError> for AgentError` gives it the same kind it had then, so
//! the control plane, the helper socket and the CLI see no change. No
//! variant carries a secret: registry credentials and secret file values
//! never reach a message.

use std::io;

use crate::error::AgentError;

/// A refused or failed app, Docker resource, recipe or secret file
/// operation on this node.
#[derive(Debug, thiserror::Error)]
pub enum AppsError {
    /// The catalog refused the spec, the artifact or the input; its text.
    #[cfg(unix)]
    #[error("{0}")]
    Rejected(String),
    /// A program could not be started.
    #[cfg(unix)]
    #[error("{program}: {source}")]
    Spawn { program: String, source: io::Error },
    /// A command failed; `command` is the program and its arguments.
    #[cfg(unix)]
    #[error("{command}: {output}")]
    CommandFailed { command: String, output: String },
    /// A folder or file could not be made or written.
    #[cfg(unix)]
    #[error("{path}: {source}")]
    File { path: String, source: io::Error },
    /// Two accounts carry Forge's mark for the app.
    #[cfg(unix)]
    #[error(
        "more than one account claims to be {environment}-{app}'s ({accounts}); remove the one Forge did not create"
    )]
    AccountClaimed { environment: String, app: String, accounts: String },
    /// Every account name for the app belongs to someone else.
    #[cfg(unix)]
    #[error(
        "the account names for {app} ({names}) belong to accounts Orbyn Forge did not create; rename or remove them"
    )]
    NamesTaken { app: String, names: String },
    /// The app has no account on the node.
    #[cfg(unix)]
    #[error("{environment}/{app} has no account on this node yet; deploy the app first")]
    NoAccount { environment: String, app: String },
    /// The account's home is not a real folder of that account.
    #[cfg(unix)]
    #[error("{home} is missing or not {name}'s folder; deploy the app again")]
    HomeMissing { home: String, name: String },
    /// The app's store is there but is not the app's own folder.
    #[cfg(unix)]
    #[error("{dir} is not the app's own folder; remove it and try again")]
    StoreNotOwn { dir: String },
    /// The named account does not exist.
    #[cfg(unix)]
    #[error("account {user} not found")]
    NoSuchAccount { user: String },
    /// The supervisor found no account for the app.
    #[cfg(unix)]
    #[error("the app's account is missing; deploy the app again")]
    AccountMissing,
    /// A system call on the launcher folder failed at `at`.
    #[cfg(unix)]
    #[error("{at}: {errno}")]
    Launcher { at: String, errno: rustix::io::Errno },
    /// Writing a launcher file failed at `at`.
    #[cfg(unix)]
    #[error("{at}: {source}")]
    LauncherWrite { at: String, source: io::Error },
    /// `.forge` is a link or not a folder.
    #[cfg(unix)]
    #[error("{path} is a symlink or not a directory; remove it and deploy again")]
    LinkedForgeDir { path: String },
    /// `.forge` is not owned by root.
    #[cfg(unix)]
    #[error("{path} is not owned by root; remove it and deploy again")]
    ForgeDirNotRoot { path: String },
    /// The launcher folder was not there after making it.
    #[cfg(unix)]
    #[error("the launcher folder could not be created")]
    NoLauncherDir,
    /// An adopted systemd unit on a node without systemd.
    #[cfg(unix)]
    #[error("{unit} is a systemd unit, but this node does not run systemd")]
    NoSystemd { unit: String },
    /// A deploy or prepare of an adopted unit.
    #[cfg(unix)]
    #[error("this service adopts {unit}, which Forge does not manage; start, stop or restart it instead")]
    AdoptedUnit { unit: String },
    /// An action the runner does not know.
    #[cfg(unix)]
    #[error("unknown action `{action}`")]
    UnknownAction { action: String },
    /// An action this runtime does not have.
    #[cfg(unix)]
    #[error("`{action}` does not apply to this runtime")]
    NotForRuntime { action: String },
    /// `runuser` is not on the node.
    #[cfg(unix)]
    #[error("runuser (util-linux) is not installed")]
    NoRunuser,
    /// A supervised run ran past its limit.
    #[cfg(unix)]
    #[error("timed out")]
    TimedOut,
    /// An image artifact was to be staged into a folder.
    #[cfg(unix)]
    #[error("an image is not fetched into a folder")]
    ImageNotStaged,
    /// `git fetch` of the release's commit failed.
    #[cfg(unix)]
    #[error("git fetch {commit} failed (is git installed and the commit reachable?): {source}")]
    GitFetch { commit: String, source: Box<AppsError> },
    /// The checkout is not the pinned commit.
    #[cfg(unix)]
    #[error("checked out {head} instead of {commit}")]
    WrongCommit { head: String, commit: String },
    /// The release archive did not download.
    #[cfg(unix)]
    #[error("download failed (archives are limited to 2 GiB): {0}")]
    Download(Box<AppsError>),
    /// The task hashing the archive panicked or was cancelled.
    #[cfg(unix)]
    #[error("hashing the archive stopped: {0}")]
    HashStopped(tokio::task::JoinError),
    /// The downloaded archive could not be read.
    #[cfg(unix)]
    #[error("cannot read the downloaded archive: {0}")]
    UnreadableArchive(io::Error),
    /// The archive's hash is not the pinned one.
    #[cfg(unix)]
    #[error("the archive's SHA-256 is {got}, not {want}: refused")]
    ChecksumMismatch { got: String, want: String },
    /// `unzip` failed.
    #[cfg(unix)]
    #[error("unzip failed (is unzip installed?): {0}")]
    Unzip(Box<AppsError>),
    /// The archive's type is not known.
    #[cfg(unix)]
    #[error("unknown archive type")]
    UnknownArchive,
    /// `stripComponents` on a zip without one top folder.
    #[cfg(unix)]
    #[error("stripComponents needs one top folder in the zip")]
    StripNeedsOneFolder,
    /// The registry refused the credentials Forge sent.
    #[cfg(unix)]
    #[error(
        "the registry {host} refused the credentials Forge has for it while pulling {from}:{tag}; check the registry for {host} in Forge (Settings > Registries): its user name, and a token that may read this image ({docker})"
    )]
    PullCredentialsRefused { host: String, from: String, tag: String, docker: String },
    /// The registry refused a pull without credentials.
    #[cfg(unix)]
    #[error(
        "the registry {host} refused to pull {from}:{tag} without credentials (or the image does not exist); for a private image add a registry for {host} in Forge (Settings > Registries, or forge registries add) and deploy again ({docker})"
    )]
    PullRefused { host: String, from: String, tag: String, docker: String },
    /// Neither the registry nor the node has the image.
    #[cfg(unix)]
    #[error(
        "the registry has no image {image}, and the node does not have it either; check the tag. The running copy was left alone"
    )]
    ImageNotFound { image: String },
    /// Three pulls failed on transient errors; `last` is the last one.
    #[cfg(unix)]
    #[error("pulling {from}:{tag} failed three times: {last}")]
    PullRetries { from: String, tag: String, last: String },
    /// A volume names a host path the policy refuses.
    #[cfg(unix)]
    #[error("volume `{volume}` is not allowed: {why}")]
    VolumeRefused { volume: String, why: String },
    /// A volume's host path resolves to a place the policy refuses.
    #[cfg(unix)]
    #[error("volume `{volume}` resolves to {real}: {why}")]
    VolumeResolves { volume: String, real: String, why: String },
    /// A bind folder could not be resolved or given to the container's user.
    #[cfg(unix)]
    #[error("{path}: {source}")]
    HostPath { path: String, source: io::Error },
    /// Connecting the container to an extra network failed.
    #[cfg(unix)]
    #[error("network `{net}`: {source}")]
    NetworkConnect { net: String, source: AgentError },
    /// The spec publishes (or listens on) a host port the agent holds.
    #[cfg(unix)]
    #[error(transparent)]
    ReservedPort(#[from] forge_core::reserved_ports::ReservedPortError),
    /// Docker could not bind a published host port: something else holds it.
    #[cfg(unix)]
    #[error(
        "a host port this service publishes ({ports}) is already in use on the node by another program or container; publish a free host port and deploy again ({source})"
    )]
    HostPortInUse { ports: String, source: AgentError },
    /// Docker has no such container.
    #[cfg(unix)]
    #[error("container not found")]
    ContainerNotFound,
    /// The service's container name belongs to someone else's container.
    #[cfg(unix)]
    #[error(
        "the container name {name} is taken on this node by {owner}, which Forge left alone; rename or remove that container, or rename this service"
    )]
    ContainerNameTaken { name: String, owner: String },
    /// A secret file or its folder could not be made, written or removed.
    #[cfg(unix)]
    #[error("{path}: {source}")]
    SecretFile { path: String, source: io::Error },
    /// A secret file folder is something else.
    #[cfg(unix)]
    #[error("{dir} is not a folder; remove it and deploy again")]
    NotAFolder { dir: String },
    /// The network belongs to Docker or Forge.
    #[cfg(unix)]
    #[error("network `{name}` belongs to Docker or Forge")]
    NetworkProtected { name: String },
    /// The container belongs to Forge.
    #[cfg(unix)]
    #[error("container `{name}` is managed by Forge; change its networks through its service")]
    ContainerManaged { name: String },
    /// The volume belongs to Forge.
    #[cfg(unix)]
    #[error("volume `{name}` belongs to Forge")]
    VolumeManaged { name: String },
    /// Containers Forge manages use the image.
    #[cfg(unix)]
    #[error("image `{id}` is used by containers Forge manages")]
    ImageInUse { id: String },
    /// The subnet does not parse.
    #[cfg(unix)]
    #[error("invalid subnet")]
    BadSubnet,
    /// The node's routes could not be read.
    #[cfg(unix)]
    #[error("reading the node's routes: {0}")]
    Routes(io::Error),
    /// The subnet overlaps a route of the node.
    #[cfg(unix)]
    #[error("{cidr} overlaps the node's route {ip}/{len}")]
    RouteOverlap { cidr: String, ip: std::net::IpAddr, len: u8 },
    /// Docker reported an error line in a streamed answer.
    #[cfg(unix)]
    #[error("Docker: {error}")]
    DockerStream { error: String },
    /// The system clock is before the Unix epoch.
    #[cfg(unix)]
    #[error("{0}")]
    Clock(std::time::SystemTimeError),
    /// The package has no Windows recipe.
    #[cfg(windows)]
    #[error("{package} is not available on Windows")]
    NotOnWindows { package: String },
    /// The recipe file could not be made.
    #[cfg(windows)]
    #[error("cannot write the recipe to {path}: {source}")]
    RecipeFile { path: String, source: io::Error },
    /// A file, process or socket error without a path.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A JSON value did not encode or decode.
    #[cfg(unix)]
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A blocking task panicked or was cancelled.
    #[cfg(unix)]
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    /// An error from another part of the agent (Docker's API, stacks' path
    /// walk), as it was.
    #[error(transparent)]
    Agent(#[from] AgentError),
}

/// A result whose error is an [`AppsError`].
pub type AppsResult<T> = Result<T, AppsError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<AppsError> for AgentError {
    fn from(e: AppsError) -> Self {
        use AppsError as A;

        let text = e.to_string();

        match e {
            A::Io(e) => Self::Io(e),
            A::Agent(e) => e,
            #[cfg(unix)]
            A::Spawn { program, source } => Self::io(program, source),
            #[cfg(unix)]
            A::File { path, source } => Self::io(path, source),
            #[cfg(unix)]
            A::Json(e) => Self::Json(e),
            #[cfg(unix)]
            A::Join(e) => Self::Join(e),
            #[cfg(unix)]
            A::Rejected(text) => Self::Invalid(text),
            #[cfg(unix)]
            A::AdoptedUnit { .. }
            | A::UnknownAction { .. }
            | A::NotForRuntime { .. }
            | A::ImageNotStaged
            | A::StripNeedsOneFolder
            | A::NotAFolder { .. }
            | A::ReservedPort(_)
            | A::BadSubnet => Self::Invalid(text),
            #[cfg(unix)]
            A::AccountClaimed { .. } | A::NamesTaken { .. } | A::ContainerNameTaken { .. } => Self::Exists(text),
            #[cfg(unix)]
            A::NoAccount { .. }
            | A::HomeMissing { .. }
            | A::NoSuchAccount { .. }
            | A::AccountMissing
            | A::ContainerNotFound => Self::NotFound(text),
            #[cfg(unix)]
            A::StoreNotOwn { .. }
            | A::LinkedForgeDir { .. }
            | A::ForgeDirNotRoot { .. }
            | A::ChecksumMismatch { .. }
            | A::PullCredentialsRefused { .. }
            | A::PullRefused { .. }
            | A::VolumeRefused { .. }
            | A::VolumeResolves { .. } => Self::Denied(text),
            #[cfg(unix)]
            A::NoSystemd { .. } | A::NoRunuser => Self::Unsupported(text),
            #[cfg(unix)]
            A::CommandFailed { .. }
            | A::GitFetch { .. }
            | A::WrongCommit { .. }
            | A::Unzip(_)
            | A::ImageNotFound { .. }
            | A::PullRetries { .. } => Self::Tool(text),
            #[cfg(unix)]
            A::Launcher { .. }
            | A::LauncherWrite { .. }
            | A::NoLauncherDir
            | A::TimedOut
            | A::Download(_)
            | A::HashStopped(_)
            | A::UnreadableArchive(_)
            | A::UnknownArchive
            | A::HostPath { .. }
            | A::NetworkConnect { .. }
            | A::HostPortInUse { .. }
            | A::SecretFile { .. }
            | A::NetworkProtected { .. }
            | A::ContainerManaged { .. }
            | A::VolumeManaged { .. }
            | A::ImageInUse { .. }
            | A::Routes(_)
            | A::RouteOverlap { .. }
            | A::DockerStream { .. }
            | A::Clock(_) => Self::Failed(text),
            #[cfg(windows)]
            A::NotOnWindows { .. } => Self::Unsupported(text),
            #[cfg(windows)]
            A::RecipeFile { .. } => Self::Failed(text),
        }
    }
}

#[cfg(test)]
mod tests;
