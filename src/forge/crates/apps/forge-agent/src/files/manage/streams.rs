//! `std::io` adapters over the confined backend's files.

use std::io::{Read, Seek, SeekFrom, Write};

use crate::error::{AgentError, AgentResult};
use crate::files::FileIo;

/// `std::io` reader over a [`FileIo`].
pub(super) struct Reader<'a, T: FileIo> {
    pub(super) f: &'a T,
    pub(super) pos: u64,
    pub(super) len: u64,
}

impl<T: FileIo> Read for Reader<'_, T> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.f.read_at(buf, self.pos).map_err(std::io::Error::other)?;
        self.pos += n as u64;

        Ok(n)
    }
}

impl<T: FileIo> Seek for Reader<'_, T> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::End(d) => i128::from(self.len) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };

        self.pos = u64::try_from(p).map_err(|_| std::io::Error::other("seek before start"))?;

        Ok(self.pos)
    }
}

/// `std::io` writer over a [`FileIo`].
pub(super) struct Writer<'a, T: FileIo> {
    pub(super) f: &'a T,
    pub(super) pos: u64,
    pub(super) end: u64,
}

impl<T: FileIo> Write for Writer<'_, T> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.f.write_all_at(buf, self.pos).map_err(std::io::Error::other)?;
        self.pos += buf.len() as u64;
        self.end = self.end.max(self.pos);

        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<T: FileIo> Seek for Writer<'_, T> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::End(d) => i128::from(self.end) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };

        self.pos = u64::try_from(p).map_err(|_| std::io::Error::other("seek before start"))?;

        Ok(self.pos)
    }
}

pub(super) fn copy_into<T: FileIo>(f: Option<&T>, size: u64, w: &mut dyn Write) -> AgentResult<()> {
    let f = f.ok_or_else(|| AgentError::failed("missing file"))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut off = 0u64;

    while off < size {
        let n = f.read_at(&mut buf, off)?;
        if n == 0 {
            break;
        }

        w.write_all(&buf[..n])?;
        off += n as u64;
    }

    Ok(())
}
