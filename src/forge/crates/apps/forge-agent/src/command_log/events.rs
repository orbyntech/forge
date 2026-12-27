//! The kernel's process events: the `proc` connector over netlink.

use std::io;
use std::os::fd::OwnedFd;

use rustix::net::netlink::{CONNECTOR, SocketAddrNetlink};
use rustix::net::{AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType};

/// `CN_IDX_PROC` and `CN_VAL_PROC` (`linux/connector.h`).
const PROC: u32 = 1;
/// `PROC_CN_MCAST_LISTEN` (`linux/cn_proc.h`).
const LISTEN: u32 = 1;
/// `struct nlmsghdr` and `struct cn_msg`.
const HEADERS: usize = 16 + 20;
/// The message that starts the events: the headers and a 4-byte operation.
const LISTEN_LEN: u32 = 40;
/// `what`, `cpu` and the timestamp in front of an event's own fields.
const EVENT_HEAD: usize = 16;
const NLMSG_DONE: u16 = 3;
/// Holds tens of thousands of events while the reader is busy.
const RECV_BUFFER: usize = 8 << 20;

/// What happened to a process. Threads are left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProcEvent {
    Fork {
        parent: u32,
        child: u32,
    },
    /// The process now runs another program.
    Exec {
        pid: u32,
    },
    Exit {
        pid: u32,
    },
    /// Events were lost: what is known about processes may be outdated.
    Lost,
}

/// A subscription to the events.
#[derive(Debug)]
pub(super) struct ProcEvents(OwnedFd);

impl ProcEvents {
    /// Subscribes. Needs root in the host's own namespaces and a kernel with
    /// `CONFIG_PROC_EVENTS`, as the distributions Forge supports have.
    pub(super) fn listen() -> io::Result<Self> {
        let fd =
            rustix::net::socket_with(AddressFamily::NETLINK, SocketType::DGRAM, SocketFlags::CLOEXEC, Some(CONNECTOR))?;

        // Without the larger buffer a burst is reported as `Lost`.
        let _ = rustix::net::sockopt::set_socket_recv_buffer_size_force(&fd, RECV_BUFFER);
        rustix::net::bind(&fd, &SocketAddrNetlink::new(0, PROC))?;
        rustix::net::send(&fd, &listen_message(), SendFlags::empty())?;

        Ok(Self(fd))
    }

    /// Waits for the next event worth knowing.
    pub(super) fn next(&self) -> io::Result<ProcEvent> {
        let mut buf = [0u8; 1024];

        loop {
            match rustix::net::recvfrom(&self.0, &mut buf[..], RecvFlags::empty()) {
                Ok((n, _, from)) => {
                    // Only the kernel (port 0) reports events.
                    let kernel = from.and_then(|a| SocketAddrNetlink::try_from(a).ok()).is_some_and(|a| a.pid() == 0);

                    if let Some(e) = parse(&buf[..n.min(buf.len())]).filter(|_| kernel) {
                        return Ok(e);
                    }
                }
                Err(rustix::io::Errno::NOBUFS) => return Ok(ProcEvent::Lost),
                Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
}

fn listen_message() -> Vec<u8> {
    let mut m = Vec::with_capacity(HEADERS + 4);

    // nlmsghdr: length, type, flags, sequence, port
    m.extend(LISTEN_LEN.to_ne_bytes());
    m.extend(NLMSG_DONE.to_ne_bytes());
    m.extend([0u8; 2 + 4 + 4]);

    // cn_msg: idx, val, seq, ack, len, flags; then the operation
    m.extend(PROC.to_ne_bytes());
    m.extend(PROC.to_ne_bytes());
    m.extend([0u8; 8]);
    m.extend(4u16.to_ne_bytes());
    m.extend([0u8; 2]);
    m.extend(LISTEN.to_ne_bytes());

    m
}

fn parse(m: &[u8]) -> Option<ProcEvent> {
    let word = |at: usize| Some(u32::from_ne_bytes(m.get(at..at + 4)?.try_into().ok()?));

    if (word(16)?, word(20)?) != (PROC, PROC) {
        return None;
    }

    let body = HEADERS + EVENT_HEAD;

    match word(HEADERS)? {
        // parent_pid, parent_tgid, child_pid, child_tgid
        1 => {
            let (parent, child, group) = (word(body + 4)?, word(body + 8)?, word(body + 12)?);
            (child == group).then_some(ProcEvent::Fork { parent, child })
        }
        2 => Some(ProcEvent::Exec { pid: word(body + 4)? }),
        0x8000_0000 => {
            let (pid, group) = (word(body)?, word(body + 4)?);
            (pid == group).then_some(ProcEvent::Exit { pid })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(what: u32, fields: &[u32]) -> Vec<u8> {
        let mut m = listen_message()[..HEADERS].to_vec();
        m.extend(what.to_ne_bytes());
        m.extend([0u8; EVENT_HEAD - 4]);

        for f in fields {
            m.extend(f.to_ne_bytes());
        }

        m
    }

    #[test]
    fn events_are_read_and_threads_left_out() {
        assert_eq!(parse(&message(1, &[10, 10, 11, 11])), Some(ProcEvent::Fork { parent: 10, child: 11 }));
        assert_eq!(parse(&message(1, &[10, 10, 12, 10])), None, "a new thread");
        assert_eq!(parse(&message(2, &[11, 11])), Some(ProcEvent::Exec { pid: 11 }));
        assert_eq!(parse(&message(0x8000_0000, &[11, 11, 0, 17])), Some(ProcEvent::Exit { pid: 11 }));
        assert_eq!(parse(&message(0x8000_0000, &[12, 11, 0, 17])), None, "a thread ended");
        assert_eq!(parse(&message(0, &[0])), None, "the kernel's acknowledgement");
        assert_eq!(parse(&message(2, &[])), None, "cut short");
        assert_eq!(parse(&[]), None);
    }
}
