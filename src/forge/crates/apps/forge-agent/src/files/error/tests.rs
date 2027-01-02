use super::*;
use crate::error::seen;

fn io_err() -> io::Error {
    io::Error::from_raw_os_error(2)
}

fn zip_err() -> ZipError {
    ZipError::FileNotFound
}

/// Every variant with the kind and text the agent reported before the
/// feature had its own type.
fn cases() -> Vec<(FilesError, &'static str, String)> {
    let gone = io_err().to_string();
    let zip = zip_err().to_string();
    let s = String::from;

    vec![
        (FilesError::CrossDevice, "Failed", s("the source and destination are on different filesystems")),
        (FilesError::DestinationExists, "Exists", s("the destination already exists")),
        (FilesError::Protected { why: s("system file") }, "Denied", s("protected path (system file)")),
        (
            FilesError::ProtectedWithin { why: s("/etc") },
            "Denied",
            s("protected path (it contains protected files: /etc)"),
        ),
        (
            FilesError::SystemFolder { why: "sudo rules" },
            "Denied",
            s("read-only system folder (sudo rules): change it in a terminal"),
        ),
        (
            FilesError::LinkOrNotFolder { path: s("/a/b") },
            "Invalid",
            s("`/a/b` is a link or not a folder; Forge does not follow links"),
        ),
        (
            FilesError::UnsafeEntry { entry: s("../x"), why: s("`..` climbs out of the destination") },
            "Failed",
            s("unsafe archive entry `../x`: `..` climbs out of the destination"),
        ),
        (FilesError::TooManyEntries, "Failed", format!("the archive has more than {ARCHIVE_MAX_ENTRIES} entries")),
        (FilesError::ExpandsTooFar, "Failed", s("the archive expands to more than 4 GiB")),
        (FilesError::ZipBomb, "Failed", s("the archive expands more than 200 times its size (possible zip bomb)")),
        (
            FilesError::EntryZipBomb { name: s("z.bin") },
            "Failed",
            s("entry `z.bin` expands more than 200 times (possible zip bomb)"),
        ),
        (FilesError::UnknownArchiveType, "Failed", s("unknown archive type")),
        (
            FilesError::ExtractDestinationExists,
            "Exists",
            s("the destination already exists; choose a new folder or use `replace`"),
        ),
        (FilesError::DestinationNotAFolder { dest: s("/f") }, "Failed", s("`/f` exists and is not a folder")),
        (FilesError::NotAZip(zip_err()), "Failed", format!("not a valid zip archive: {zip}")),
        (FilesError::DamagedZip(zip_err()), "Failed", format!("damaged zip archive: {zip}")),
        (FilesError::NotATar(io_err()), "Failed", format!("not a valid tar archive: {gone}")),
        (FilesError::DamagedTar(io_err()), "Failed", format!("damaged tar archive: {gone}")),
        (
            FilesError::DamagedEntry { name: s("a.txt"), source: io_err() },
            "Failed",
            format!("damaged archive entry `a.txt`: {gone}"),
        ),
        (FilesError::NoSpaceToExtract, "Failed", s("not enough free space to extract")),
        (FilesError::EntryCollides { entry: s("a") }, "Failed", s("archive entry `a` collides with a file")),
        (FilesError::EmptyEntry, "Failed", s("empty entry")),
        (FilesError::EntryTwice { entry: s("a/b") }, "Exists", s("archive entry `a/b` appears twice")),
        (FilesError::ZipOnlyOnWindows, "Unsupported", s("Windows nodes create .zip archives only")),
        (FilesError::ArchiveExists, "Exists", s("the archive already exists; choose another name")),
        (FilesError::MissingFile, "Failed", s("missing file")),
        (FilesError::NoDestination, "Failed", s("internal: no destination")),
        (FilesError::ArchiveGone, "NotFound", s("that archive is gone")),
        (FilesError::TooManyToChange, "Failed", s("too many entries to change at once")),
        (FilesError::NoSuchId { kind: s("user"), name: s("nobody-x") }, "Failed", s("no user `nobody-x` on this node")),
        (FilesError::Io(io_err()), "Io", gone),
        (FilesError::Zip(zip_err()), "Other", zip),
        (FilesError::Agent(AgentError::busy("`x` is busy")), "Busy", s("`x` is busy")),
        (FilesError::Agent(AgentError::not_found("`x` was not found")), "NotFound", s("`x` was not found")),
    ]
}

/// Every variant reaches the control plane with the kind and text the
/// agent reported before the feature had its own type.
#[test]
fn each_variant_keeps_its_kind_and_text() {
    for (e, kind, text) in cases() {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(e), (kind, text));
    }
}

/// Every operation condition with the kind and text the agent reported
/// before it was a variant.
fn op_cases() -> Vec<(OpError, &'static str, String)> {
    let s = String::from;
    let open = String::from("(");
    let pattern = regex::Regex::new(&open).err().unwrap_or_else(|| panic!("compiled"));
    let bad = format!("invalid pattern: {pattern}");

    vec![
        (OpError::Rejected(s("path must be absolute")), "Invalid", s("path must be absolute")),
        (OpError::VersionChanged, "Failed", s("source changed: the file was modified or replaced")),
        (
            OpError::PermissionsNeedLinux,
            "Failed",
            s("permissions can be changed on Linux node and directory roots only"),
        ),
        (OpError::OwnersNeedLinux, "Failed", s("owners can be changed on Linux node and directory roots only")),
        (OpError::ListedLink { path: s("/l") }, "Failed", s("`/l` is a link; Forge does not follow links")),
        (OpError::NotADirectory { path: s("/f") }, "Failed", s("`/f` is not a directory")),
        (OpError::NotARegularFile { name: s("d") }, "Failed", s("`d` is not a regular file")),
        (OpError::ProtectedHardLink, "Denied", s("protected path (hard link to a protected file)")),
        (
            OpError::FolderMissing { what: "the destination folder", dir: s("/a") },
            "NotFound",
            s("the destination folder /a does not exist"),
        ),
        (
            OpError::FolderParentMissing { what: "the destination folder", dir: s("/a/b"), parent: s("/a") },
            "NotFound",
            s("the destination folder /a/b does not exist (its parent folder /a is missing)"),
        ),
        (
            OpError::FolderUnavailable { what: "the destination folder", dir: s("/a") },
            "NotFound",
            s("the destination folder /a is not available"),
        ),
        (
            OpError::ParentMissing { parent: s("/x") },
            "NotFound",
            s("parent folder /x does not exist; create it first or use `parents`"),
        ),
        (OpError::AlreadyExists { path: s("/d") }, "Exists", s("`/d` already exists")),
        (OpError::TooManyToDelete, "Failed", s("too many entries to delete at once")),
        (OpError::NotAFile, "Failed", s("not a regular file")),
        (OpError::NoSpaceAtDestination, "Failed", s("not enough free space at the destination")),
        (OpError::TooLargeToCopy, "Failed", s("too large to copy at once (limit: 10,000 entries or 1 GiB)")),
        (OpError::LockPoisoned, "Failed", s("lock poisoned")),
        (OpError::PathBusy, "Busy", s("another change to this path is in progress; try again")),
        (OpError::BadChunk, "Failed", s("chunk is not valid base64")),
        (OpError::UploadGone, "NotFound", s("the upload was not started or has expired")),
        (OpError::UploadOffset { have: 3, offset: 9 }, "Failed", s("upload is at byte 3, not 9; resume from there")),
        (OpError::UploadIncomplete { have: 3, size: 5 }, "Invalid", s("upload incomplete: 3 of 5 bytes received")),
        (OpError::ChecksumMismatch, "Invalid", s("checksum mismatch: the uploaded bytes differ from the source")),
        (OpError::ExistsNotAFile { path: s("/d") }, "Failed", s("`/d` exists and is not a regular file")),
        (OpError::ChangedSinceOpened, "Failed", s("source changed: the file was modified since you opened it")),
        (OpError::DeletedSinceOpened, "Failed", s("source changed: the file was deleted since you opened it")),
        (OpError::CreatedMeanwhile, "Exists", s("the destination was created by someone else meanwhile")),
        (OpError::NoTrashInContainers, "Failed", s("containers have no trash; delete permanently instead")),
        (
            OpError::TooLargeForTrash,
            "Invalid",
            s("too large to move to the trash from this filesystem; delete permanently instead"),
        ),
        (OpError::NoSuchTrashEntry, "NotFound", s("that trash entry does not exist for this root")),
        (OpError::OriginalFolderGone, "NotFound", s("the original folder no longer exists; recreate it first")),
        (OpError::RestoreTargetExists, "Exists", s("something now exists at the original path")),
        (OpError::NoSuchRevision, "NotFound", s("that revision does not exist")),
        (OpError::BadPattern(pattern), "Failed", bad),
        (OpError::SearchesBusy, "Busy", s("the node is busy with other searches; try again shortly")),
        (OpError::SearchStart(io_err()), "Failed", format!("cannot start the search: {}", io_err())),
        (OpError::SearchStopped, "Failed", s("the search stopped unexpectedly")),
        (OpError::Panicked, "Failed", s("file operation panicked")),
        #[cfg(not(target_os = "linux"))]
        (OpError::AppRootsNeedLinux, "Unsupported", s("app roots need a Linux node")),
        #[cfg(not(unix))]
        (OpError::ContainersNeedLinux, "Unsupported", s("container files are not supported on Windows nodes")),
        #[cfg(unix)]
        (OpError::ContainerNotFound, "NotFound", s("the container was not found")),
        #[cfg(unix)]
        (OpError::ContainerReplaced, "Failed", s("the container was replaced; reopen it")),
        #[cfg(unix)]
        (OpError::ContainerStopped, "Failed", s("the container is not running; start it to browse its files")),
        #[cfg(unix)]
        (OpError::ContainerNoProcess, "Failed", s("the container has no running process")),
        (
            OpError::ContainerRestarted,
            "Failed",
            s("the container was restarted or replaced during the operation; check the result and retry"),
        ),
    ]
}

/// Every operation condition reaches the control plane with its old kind
/// and text, directly and through `FilesError`.
#[test]
fn each_op_condition_keeps_its_kind_and_text() {
    for (e, kind, text) in op_cases() {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(FilesError::from(e)), (kind, text));
    }

    let json = serde_json::from_str::<u8>("x").err().unwrap_or_else(|| panic!("parsed"));
    let text = json.to_string();
    assert_eq!(seen(FilesError::Json(json)), ("Json", text));
}

/// A system error of this platform.
#[cfg(unix)]
fn sys_err() -> super::backend::SysError {
    rustix::io::Errno::NOENT
}

/// A system error of this platform.
#[cfg(windows)]
fn sys_err() -> super::backend::SysError {
    io_err()
}

/// Every backend condition with the kind and text the agent reported
/// before it was a variant.
fn backend_cases() -> Vec<(BackendError, &'static str, String)> {
    let s = String::from;
    let sys = sys_err().to_string();

    let mut cases = vec![
        (BackendError::NotFoundAt { what: s("a") }, "NotFound", s("`a` was not found")),
        (BackendError::PermissionDenied { what: s("a") }, "Denied", s("permission denied on `a`")),
        (BackendError::DiskFull, "Failed", s("the disk is full")),
        (BackendError::ReadOnly, "Denied", s("the filesystem is read-only")),
        (BackendError::NotEmpty { what: s("d") }, "Invalid", s("`d` is not empty")),
        (BackendError::Sys { what: s("a"), source: sys_err() }, "Failed", format!("`a`: {sys}")),
        (BackendError::ReadFailed(sys_err()), "Failed", format!("read failed: {sys}")),
        (BackendError::WriteFailed, "Failed", s("write failed")),
        (BackendError::StoreCreate(io_err()), "Failed", format!("cannot create Forge's file store: {}", io_err())),
    ];

    #[cfg(unix)]
    cases.extend([
        (
            BackendError::LinkOrNotDir { what: s("a") },
            "Invalid",
            s("`a` is a link or not a directory; Forge does not follow links"),
        ),
        (BackendError::IsDirectory { what: s("d") }, "Invalid", s("`d` is a directory")),
        (BackendError::BusyAt { what: s("x") }, "Busy", s("`x` is busy")),
        (BackendError::AppRootHere, "Failed", s("an app root runs as the app's account, not here")),
        (BackendError::NoContainerProcess, "Failed", s("container root without a process")),
        (BackendError::TheRootItself, "Failed", s("cannot do that to the root itself")),
        (BackendError::IsLink { name: s("l") }, "Invalid", s("`l` is a link; Forge does not follow links")),
        (BackendError::NotFileOrFolder { name: s("p") }, "Failed", s("`p` is not a regular file or folder")),
    ]);

    #[cfg(windows)]
    cases.extend([
        (
            BackendError::BadWindowsChar { name: s("a:b") },
            "Invalid",
            s("`a:b` contains a character Windows does not allow (alternate data streams are not supported)"),
        ),
        (BackendError::TrailingDotOrSpace { name: s("a.") }, "Failed", s("`a.` ends with a dot or space")),
        (
            BackendError::ShortName { name: s("PROGRA~3") },
            "Denied",
            s("protected path (`PROGRA~3` looks like an 8.3 short name; use the long name)"),
        ),
        (BackendError::ReservedName { name: s("CON") }, "Failed", s("`CON` is a reserved device name")),
        (
            BackendError::NotADrive { name: s("x") },
            "Failed",
            s("`x` is not a drive; paths start with a drive such as /C:/"),
        ),
        (BackendError::ApprovedIsRoot, "Failed", s("an approved directory cannot be `/`")),
        (BackendError::ApprovedMissing, "NotFound", s("the approved directory is missing")),
        (BackendError::DrivesOnly, "Failed", s("the node root lists drives only")),
        (
            BackendError::Reparse { name: s("j") },
            "Invalid",
            s("`j` is a link, junction or mount point; Forge does not follow them"),
        ),
        (BackendError::NotAFolderOnTheWay { name: s("f") }, "Invalid", s("`f` is not a directory")),
        (BackendError::FileIsLink, "Invalid", s("the file is a link; Forge does not follow links")),
        (BackendError::DriveNotFound { drive: s("Q:") }, "NotFound", s("drive `Q:` was not found")),
        (
            BackendError::NoLinkCopies { name: s("l") },
            "Unsupported",
            s("`l` is a link; copying links is not supported on Windows"),
        ),
        (BackendError::NoPermissionsYet, "Unsupported", s("changing permissions is not supported on Windows yet")),
        (BackendError::NoOwnersYet, "Unsupported", s("changing owners is not supported on Windows yet")),
        (BackendError::Icacls(io_err()), "Failed", format!("cannot run icacls: {}", io_err())),
        (BackendError::IcaclsFailed, "Failed", s("icacls could not read the ACL")),
    ]);

    cases
}

/// Every backend condition reaches the control plane with its old kind and
/// text, directly and through `FilesError`.
#[test]
fn each_backend_condition_keeps_its_kind_and_text() {
    for (e, kind, text) in backend_cases() {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(FilesError::from(e)), (kind, text));
    }
}

/// A raw errno passes through as the agent's `Os` error.
#[cfg(unix)]
#[test]
fn a_raw_errno_keeps_its_kind_and_text() {
    let text = sys_err().to_string();
    assert_eq!(seen(FilesError::Os(sys_err())), ("Other", text));
}

/// Every app-worker condition with the kind and text the agent reported
/// before it was a variant.
#[cfg(target_os = "linux")]
fn worker_cases() -> Vec<(AppWorkerError, &'static str, String)> {
    let s = String::from;
    let gone = io_err().to_string();
    let json = serde_json::from_str::<u8>("x").err().unwrap_or_else(|| panic!("parsed"));
    let bad_json = format!("invalid request: {json}");

    vec![
        (
            AppWorkerError::OwnerChange,
            "Denied",
            s("files in an app's folder belong to the app's account; changing the owner is not allowed"),
        ),
        (
            AppWorkerError::Launcher,
            "Denied",
            s("`.forge` holds the app's launcher, which Forge manages; it cannot be changed here"),
        ),
        (AppWorkerError::AppFolderItself, "Denied", s("the app's folder itself cannot be moved or removed here")),
        (AppWorkerError::NotAnAppRoot, "Failed", s("not an app root")),
        (AppWorkerError::RequestTooLarge, "Failed", s("the request is too large")),
        (AppWorkerError::ShuttingDown, "Failed", s("the file service is shutting down")),
        (AppWorkerError::NoHelperBinary(io_err()), "Failed", format!("cannot find the helper binary: {gone}")),
        (AppWorkerError::WorkerStart(io_err()), "Failed", format!("cannot start the file worker: {gone}")),
        (AppWorkerError::NoInput, "Failed", s("no worker input")),
        (AppWorkerError::NoOutput, "Failed", s("no worker output")),
        (AppWorkerError::AnswerTooLarge, "Failed", s("the file worker's answer is too large")),
        (AppWorkerError::TimedOut { secs: 30 }, "Failed", s("the operation did not finish within 30 s")),
        (AppWorkerError::InvalidAnswer, "Failed", s("the file worker sent an invalid answer")),
        (AppWorkerError::Worker(s("`x` was not found")), "Failed", s("`x` was not found")),
        (AppWorkerError::Usage, "Failed", s("usage: file-worker <uid> <gid> <base> <store>")),
        (AppWorkerError::BadUid, "Failed", s("bad uid")),
        (AppWorkerError::BadGid, "Failed", s("bad gid")),
        (AppWorkerError::BadBase(s("path must be absolute")), "Invalid", s("path must be absolute")),
        (AppWorkerError::InvalidRequest(json), "Failed", bad_json),
        (AppWorkerError::NotTheAppsFolder, "Denied", s("refused: not the app's folder")),
        (AppWorkerError::AsRoot, "Denied", s("refused: a worker never runs as root")),
        (AppWorkerError::WrongAccount, "Denied", s("refused: the worker does not run as the app's account")),
        (AppWorkerError::OtherGroups, "Denied", s("refused: the worker holds other groups")),
    ]
}

/// Every app-worker condition reaches the control plane with its old kind
/// and text, directly and through `FilesError`.
#[cfg(target_os = "linux")]
#[test]
fn each_worker_condition_keeps_its_kind_and_text() {
    for (e, kind, text) in worker_cases() {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(FilesError::from(e)), (kind, text));
    }
}
