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
