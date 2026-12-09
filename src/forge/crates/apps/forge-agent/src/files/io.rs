//! Reading, hashing, copying and removing through the confined backend.

use forge_core::files::{UPLOAD_PREFIX, is_forge_internal};

use crate::error::{AgentError, AgentResult};

use super::{Budget, FileIo, FilesError, Fs, Kind, MAX_COPY_ENTRIES, MAX_DELETE_ENTRIES, hex, random_id, with};

pub(super) fn write_small<F: Fs>(fs: &F, path: &[String], data: &[u8]) -> AgentResult<()> {
    let f = fs.open_write(path, true, true)?;
    f.write_all_at(data, 0)?;

    f.sync()
}

pub(super) fn read_all<F: Fs>(fs: &F, path: &[String], max: u64) -> AgentResult<Vec<u8>> {
    let f = fs.open_read(path)?;
    let size = f.meta()?.size.min(max);

    read_range(&f, 0, size)
}

pub(crate) fn read_range<T: FileIo>(f: &T, offset: u64, want: u64) -> AgentResult<Vec<u8>> {
    let mut buf = vec![0u8; usize::try_from(want).unwrap_or(0)];
    let mut got = 0usize;

    while got < buf.len() {
        match f.read_at(&mut buf[got..], offset + got as u64)? {
            0 => break,
            n => got += n,
        }
    }

    buf.truncate(got);

    Ok(buf)
}

pub(super) fn sha256_of<T: FileIo>(f: &T, size: u64) -> AgentResult<String> {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 1024 * 1024];
    let mut off = 0u64;

    while off < size {
        let n = f.read_at(&mut buf, off)?;
        if n == 0 {
            break;
        }

        ctx.update(&buf[..n]);
        off += n as u64;
    }

    Ok(hex(ctx.finish().as_ref()))
}

/// Removes a tree without following links.
pub(crate) fn remove_tree<F: Fs>(fs: &F, path: &[String], count: &mut usize) -> AgentResult<()> {
    *count += 1;

    if *count > MAX_DELETE_ENTRIES {
        return Err(AgentError::failed("too many entries to delete at once"));
    }

    let m = fs.stat(path)?;
    if m.kind == Kind::Dir {
        let (names, _, _) = fs.read_dir(path)?;

        for n in names {
            remove_tree(fs, &with(path, n), count)?;
        }

        fs.remove_dir(path)
    } else {
        fs.remove_file(path)
    }
}

/// Streams a regular file from `src` into `dst` through a private
/// temporary file next to the destination, then renames it into place.
pub(super) fn copy_file<F: Fs>(
    src_fs: &F,
    from: &[String],
    dst_fs: &F,
    to: &[String],
    replace: bool,
) -> AgentResult<()> {
    let src = src_fs.open_read(from)?;
    let m = src.meta()?;
    if m.kind != Kind::File {
        return Err(AgentError::failed("not a regular file"));
    }

    if let Some(free) = dst_fs.free_bytes(to)
        && free < m.size
    {
        return Err(AgentError::failed("not enough free space at the destination"));
    }

    let mut tmp = to.to_vec();
    if let Some(last) = tmp.last_mut() {
        *last = format!("{UPLOAD_PREFIX}{}.part", random_id());
    }

    let out = dst_fs.open_write(&tmp, true, true)?;
    let result = (|| {
        let mut buf = vec![0u8; 1024 * 1024];
        let mut off = 0u64;

        while off < m.size {
            let n = src.read_at(&mut buf, off)?;
            if n == 0 {
                break;
            }

            out.write_all_at(&buf[..n], off)?;
            off += n as u64;
        }

        out.sync()?;
        out.chown_like(&m)?;
        dst_fs.rename(&tmp, dst_fs, to, replace).map_err(AgentError::from)
    })();

    if result.is_err() {
        let _ = dst_fs.remove_file(&tmp);
    }

    result
}

/// Vets a source and destination path pair (protected paths).
type PairCheck<'a> = dyn Fn(&[String], &[String]) -> AgentResult<()> + 'a;

/// Copies a file, link or directory tree between roots of this platform.
/// `check` vets every source and destination path (protected paths).
pub(super) fn copy_tree<F: Fs>(
    src_fs: &F,
    from: &[String],
    dst_fs: &F,
    to: &[String],
    replace: bool,
    budget: &mut Budget,
    check: &PairCheck<'_>,
) -> AgentResult<()> {
    check(from, to)?;
    let m = src_fs.stat(from)?;
    budget.take(&m)?;

    match m.kind {
        Kind::File => {
            copy_file(src_fs, from, dst_fs, to, replace)?;
            Ok(())
        }
        Kind::Symlink => {
            if replace {
                let _ = dst_fs.remove_file(to);
            }

            dst_fs.symlink(m.link_target.as_deref().unwrap_or_default(), to)
        }
        Kind::Dir => {
            match dst_fs.mkdir(to) {
                Ok(()) => dst_fs.inherit_owner(to)?,
                Err(FilesError::DestinationExists) if replace => {}
                Err(e) => return Err(AgentError::from(e)),
            }

            let (names, _, _) = src_fs.read_dir(from)?;

            for n in names.into_iter().filter(|n| !is_forge_internal(n)) {
                copy_tree(src_fs, &with(from, n.clone()), dst_fs, &with(to, n), replace, budget, check)?;
            }

            Ok(())
        }
        // Sockets, devices and FIFOs are not copied.
        Kind::Other => Ok(()),
    }
}

/// Size of a tree (bounded walk; `u64::MAX` when too large to count).
pub(super) fn tree_size<F: Fs>(fs: &F, path: &[String]) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_vec()];
    let mut seen = 0usize;

    while let Some(p) = stack.pop() {
        seen += 1;

        if seen > MAX_COPY_ENTRIES * 10 {
            return u64::MAX;
        }

        let Ok(m) = fs.stat(&p) else { continue };
        if m.kind == Kind::Dir {
            if let Ok((names, _, _)) = fs.read_dir(&p) {
                stack.extend(names.into_iter().map(|n| with(&p, n)));
            }
        } else {
            total = total.saturating_add(m.size);
        }
    }

    total
}
