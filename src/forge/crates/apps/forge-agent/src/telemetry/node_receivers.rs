//! The node's syslog and GELF receivers (D-188): syslog (RFC 5424/3164) on
//! UDP and TCP port [`SYSLOG_PORT`], GELF on UDP and TCP port [`GELF_PORT`],
//! on the same addresses as the log listener (loopback, the Docker bridge
//! gateway and the optional extra address), never a wildcard. Messages carry
//! no key: each is appended to the spool as it came, and the analytics
//! worker attributes it by the name it gives (APP-NAME, TAG, `_service`).
//!
//! A bounded queue feeds one writer, so a flood drops messages (counted as
//! refused) instead of blocking the receivers.

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use forge_core::spool::BodyFormat;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinHandle;

use crate::telemetry::spool::Spool;

/// The syslog port (not 514: the agent does not run as root).
pub const SYSLOG_PORT: u16 = forge_core::reserved_ports::SYSLOG_PORT;
/// GELF's usual port.
pub const GELF_PORT: u16 = forge_core::reserved_ports::GELF_PORT;
/// Longest message read; longer ones are cut (TCP) or dropped (UDP).
const MAX_MESSAGE: usize = forge_core::node_logs::MAX_MESSAGE_BYTES;
/// Messages waiting for the writer.
const QUEUE: usize = 10_000;
/// Open TCP connections across both receivers.
const MAX_CONNECTIONS: usize = 64;
/// A TCP connection that sends nothing for this long is closed.
const IDLE: Duration = Duration::from_secs(300);
/// GELF chunks of one message must all arrive within this time.
const CHUNK_WAIT: Duration = Duration::from_secs(5);
/// Most GELF messages being reassembled at once.
const MAX_PENDING: usize = 1_000;
/// Most bytes held by GELF messages being reassembled, on one socket.
const MAX_PENDING_BYTES: usize = 8 * 1024 * 1024;
/// A TCP frame must arrive whole within this time once it started.
const FRAME_DEADLINE: Duration = Duration::from_secs(30);
/// Most digits of an octet-counted syslog length.
const MAX_LENGTH_DIGITS: u64 = 10;

type Queue = mpsc::Sender<(BodyFormat, String)>;

/// Keeps a receiver per wanted address until `shutdown`. `wanted` is the
/// log listener's address set; only the IPs are used.
pub async fn run(spool: Arc<Spool>, mut wanted: watch::Receiver<Vec<SocketAddr>>, mut shutdown: watch::Receiver<bool>) {
    let (tx, rx) = mpsc::channel(QUEUE);
    let writer = tokio::spawn(write_all(spool.clone(), rx));
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut bound: HashMap<IpAddr, Vec<JoinHandle<()>>> = HashMap::new();

    loop {
        let ips: HashSet<IpAddr> = wanted.borrow_and_update().iter().map(SocketAddr::ip).collect();
        bound.retain(|ip, tasks| {
            let keep = ips.contains(ip);

            if !keep {
                tasks.iter().for_each(JoinHandle::abort);
            }

            keep
        });

        for ip in ips {
            if let std::collections::hash_map::Entry::Vacant(slot) = bound.entry(ip) {
                slot.insert(start(ip, &tx, &spool, &slots).await);
            }
        }

        tokio::select! {
            r = wanted.changed() => if r.is_err() { break },
            _ = shutdown.changed() => break,
        }
    }

    bound.values().flatten().for_each(JoinHandle::abort);
    drop(tx);
    let _ = writer.await;
}

/// Binds the four receivers on `ip`; one that fails to bind is logged and
/// tried again when the address set changes.
async fn start(ip: IpAddr, tx: &Queue, spool: &Arc<Spool>, slots: &Arc<Semaphore>) -> Vec<JoinHandle<()>> {
    let mut tasks = Vec::new();

    for (port, fmt) in [(SYSLOG_PORT, BodyFormat::Syslog), (GELF_PORT, BodyFormat::Gelf)] {
        let addr = SocketAddr::new(ip, port);

        match UdpSocket::bind(addr).await {
            Ok(s) => tasks.push(tokio::spawn(udp(s, fmt, tx.clone(), spool.clone()))),
            Err(e) => tracing::warn!(%addr, error = %e, "the node could not open its UDP log receiver"),
        }

        match TcpListener::bind(addr).await {
            Ok(l) => tasks.push(tokio::spawn(tcp(l, fmt, tx.clone(), spool.clone(), slots.clone()))),
            Err(e) => tracing::warn!(%addr, error = %e, "the node could not open its TCP log receiver"),
        }
    }

    tasks
}

/// Hands a message to the writer; a full queue drops it.
fn offer(tx: &Queue, spool: &Spool, fmt: BodyFormat, text: String) {
    if text.trim().is_empty() {
        return;
    }

    if tx.try_send((fmt, text)).is_err() {
        spool.count_refused();
    }
}

/// Most messages handed to one blocking write.
const WRITE_BATCH: usize = 256;

/// Appends queued messages, in order, until every sender is gone and the
/// queue is empty. It waits on the queue without a blocking-pool thread
/// and borrows one only to write what has arrived.
async fn write_all(spool: Arc<Spool>, mut rx: mpsc::Receiver<(BodyFormat, String)>) {
    let mut batch = Vec::with_capacity(WRITE_BATCH);

    while rx.recv_many(&mut batch, WRITE_BATCH).await > 0 {
        let spool = spool.clone();
        let msgs = std::mem::take(&mut batch);

        if let Err(e) = tokio::task::spawn_blocking(move || write_batch(&spool, msgs)).await {
            tracing::warn!(error = %e, "a batch of node log messages was not spooled");
        }
    }
}

/// Appends one batch of messages to the spool.
fn write_batch(spool: &Spool, msgs: Vec<(BodyFormat, String)>) {
    for (fmt, text) in msgs {
        if spool.accepting().is_err() {
            spool.count_refused();
            continue;
        }

        if let Err(e) = spool.append_app_log_as("", fmt, &text, crate::telemetry::log_listener::now_ms()) {
            tracing::debug!(error = ?e, "a node log message was not spooled");
        }
    }
}

async fn udp(socket: UdpSocket, fmt: BodyFormat, tx: Queue, spool: Arc<Spool>) {
    let mut buf = vec![0u8; 65_536];
    let mut chunks = Chunks::default();

    loop {
        let Ok((n, _)) = socket.recv_from(&mut buf).await else { continue };
        let datagram = &buf[..n];

        let text = match fmt {
            BodyFormat::Gelf => match chunks.take(datagram, Instant::now()) {
                Some(whole) => gelf_text(&whole),
                None => continue,
            },
            _ => String::from_utf8(datagram.to_vec()).ok(),
        };

        if let Some(t) = text {
            offer(&tx, &spool, fmt, t);
        }
    }
}

async fn tcp(listener: TcpListener, fmt: BodyFormat, tx: Queue, spool: Arc<Spool>, slots: Arc<Semaphore>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else { continue };

        // Over the connection limit the new connection is closed at once.
        let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
        let (tx, spool) = (tx.clone(), spool.clone());

        tokio::spawn(async move {
            let _permit = permit;
            let _ = tokio::time::timeout(Duration::from_secs(24 * 3600), connection(stream, fmt, &tx, &spool)).await;
        });
    }
}

/// Reads one TCP connection: syslog frames are octet-counted
/// (`<len> <msg>`, RFC 6587) or end with a newline; GELF frames end with a
/// NUL byte.
async fn connection(stream: TcpStream, fmt: BodyFormat, tx: &Queue, spool: &Spool) {
    let mut r = BufReader::new(stream);
    let end = if fmt == BodyFormat::Gelf { b'\0' } else { b'\n' };

    loop {
        let first = match tokio::time::timeout(IDLE, r.fill_buf()).await {
            Ok(Ok(b)) if !b.is_empty() => b[0],
            _ => return,
        };

        // A frame that started must finish within FRAME_DEADLINE, so a slow
        // sender can't hold a connection slot (security review of #69).
        let read = async {
            if fmt == BodyFormat::Syslog && first.is_ascii_digit() {
                octet_counted(&mut r).await
            } else {
                read_frame(&mut r, end).await
            }
        };
        let Ok(Some(frame)) = tokio::time::timeout(FRAME_DEADLINE, read).await else { return };

        if let Ok(text) = String::from_utf8(frame) {
            offer(tx, spool, fmt, text.trim_end_matches(['\n', '\r', '\0']).to_owned());
        }
    }
}

/// One frame up to `end`, or NUL as well (Python's `SysLogHandler` ends TCP
/// syslog messages with NUL, not a newline). At most [`MAX_MESSAGE`] bytes
/// are kept; the rest of a longer frame is skipped. `None` at the end of
/// the connection with nothing read.
async fn read_frame(r: &mut BufReader<TcpStream>, end: u8) -> Option<Vec<u8>> {
    let mut frame = Vec::new();

    loop {
        let buf = r.fill_buf().await.ok()?;

        if buf.is_empty() {
            return (!frame.is_empty()).then_some(frame);
        }

        let stop = buf.iter().position(|b| *b == end || *b == b'\0');
        let take = stop.map_or(buf.len(), |i| i + 1);
        let room = (MAX_MESSAGE + 1).saturating_sub(frame.len());
        frame.extend_from_slice(&buf[..take.min(room)]);
        r.consume(take);

        if stop.is_some() {
            frame.truncate(MAX_MESSAGE);

            return Some(frame);
        }
    }
}

/// One octet-counted syslog frame (`123 <34>1 …`).
async fn octet_counted(r: &mut BufReader<TcpStream>) -> Option<Vec<u8>> {
    let mut len = Vec::new();
    (&mut *r).take(MAX_LENGTH_DIGITS + 1).read_until(b' ', &mut len).await.ok()?;

    if len.last() != Some(&b' ') {
        return None;
    }

    let n: usize = std::str::from_utf8(&len).ok()?.trim().parse().ok().filter(|n| *n <= MAX_MESSAGE)?;
    let mut frame = vec![0u8; n];
    r.read_exact(&mut frame).await.ok()?;

    Some(frame)
}

/// A GELF datagram's JSON: gzip (`1f 8b`), zlib (`78 ..`) or plain.
#[must_use]
pub fn gelf_text(datagram: &[u8]) -> Option<String> {
    let mut out = String::new();
    let limit = MAX_MESSAGE as u64;

    match datagram {
        [0x1f, 0x8b, ..] => flate2::read::GzDecoder::new(datagram).take(limit).read_to_string(&mut out).ok()?,
        [0x78, ..] => flate2::read::ZlibDecoder::new(datagram).take(limit).read_to_string(&mut out).ok()?,
        _ if datagram.len() > MAX_MESSAGE => return None,
        _ => return String::from_utf8(datagram.to_vec()).ok(),
    };

    Some(out)
}

/// When a chunked message's first chunk came, and the chunks so far.
type Pending = (Instant, Vec<Option<Vec<u8>>>);

impl Chunks {
    /// Forgets messages whose chunks did not all come within [`CHUNK_WAIT`].
    fn expire(&mut self, now: Instant) {
        let before = self.pending.len();
        let mut freed = 0;
        self.pending.retain(|_, (at, parts)| {
            let keep = now.duration_since(*at) < CHUNK_WAIT;

            if !keep {
                freed += parts.iter().flatten().map(Vec::len).sum::<usize>();
            }

            keep
        });

        if self.pending.len() != before {
            self.bytes = self.bytes.saturating_sub(freed);
        }
    }

    fn drop_message(&mut self, id: &[u8; 8]) {
        if let Some((_, parts)) = self.pending.remove(id) {
            self.bytes = self.bytes.saturating_sub(parts.iter().flatten().map(Vec::len).sum());
        }
    }
}

/// GELF chunk reassembly: `1e 0f`, an 8-byte message id, the chunk's
/// number and the count (at most 128), then the data.
#[derive(Debug, Default)]
pub struct Chunks {
    pending: HashMap<[u8; 8], Pending>,
    /// Bytes held across `pending`.
    bytes: usize,
}

impl Chunks {
    /// The whole datagram when `d` completes a message (or is not chunked).
    pub fn take(&mut self, d: &[u8], now: Instant) -> Option<Vec<u8>> {
        let Some(rest) = d.strip_prefix(&[0x1e, 0x0f]) else { return Some(d.to_vec()) };

        if rest.len() < 10 {
            return None;
        }

        let id: [u8; 8] = rest[..8].try_into().ok()?;
        let (seq, count) = (usize::from(rest[8]), usize::from(rest[9]));

        if count == 0 || count > 128 || seq >= count {
            return None;
        }

        self.expire(now);

        if !self.pending.contains_key(&id) && self.pending.len() >= MAX_PENDING {
            return None;
        }

        let data = &rest[10..];

        // A global byte budget, and no message over the size cap (review of #69).
        if self.bytes + data.len() > MAX_PENDING_BYTES {
            return None;
        }

        let (_, parts) = self.pending.entry(id).or_insert_with(|| (now, vec![None; count]));

        if parts.len() != count || parts[seq].is_some() {
            return None;
        }

        let held: usize = parts.iter().flatten().map(Vec::len).sum();

        if held + data.len() > MAX_MESSAGE {
            self.drop_message(&id);
            return None;
        }

        parts[seq] = Some(data.to_vec());
        self.bytes += data.len();

        if parts.iter().any(Option::is_none) {
            return None;
        }

        let (_, parts) = self.pending.remove(&id)?;
        self.bytes = self.bytes.saturating_sub(parts.iter().flatten().map(Vec::len).sum());

        Some(parts.into_iter().flatten().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gelf_chunks_are_reassembled_and_decompressed() {
        let json = br#"{"short_message":"hello from docker","_service":"api"}"#;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, json).unwrap();
        let packed = gz.finish().unwrap();
        let (a, b) = packed.split_at(packed.len() / 2);
        let chunk = |seq: u8, data: &[u8]| [&[0x1e, 0x0f][..], &[7; 8], &[seq, 2], data].concat();
        let now = Instant::now();
        let mut c = Chunks::default();

        assert_eq!(c.take(&chunk(1, b), now), None, "waits for the rest");
        let whole = c.take(&chunk(0, a), now).unwrap();
        assert_eq!(gelf_text(&whole).unwrap().as_bytes(), json);
        assert_eq!(c.take(json, now).unwrap(), json, "an unchunked datagram passes through");

        // A message whose other chunks never come is forgotten.
        c.take(&chunk(0, a), now);
        assert!(c.take(&chunk(1, b), now + CHUNK_WAIT + Duration::from_secs(1)).is_none());
    }

    /// Security review of #69: chunks can't grow memory past the budget,
    /// and a reassembled message can't pass the size cap.
    #[test]
    fn gelf_chunks_are_bounded() {
        let now = Instant::now();
        let mut c = Chunks::default();
        let big = vec![b'x'; 60_000];

        for id in 0u8..=200 {
            let d = [&[0x1e, 0x0f][..], &[id; 8], &[0, 128], &big].concat();
            c.take(&d, now);
        }

        assert!(c.bytes <= MAX_PENDING_BYTES, "{}", c.bytes);

        let mut c = Chunks::default();
        let first = [&[0x1e, 0x0f][..], &[9; 8], &[0, 3], &big].concat();
        let second = [&[0x1e, 0x0f][..], &[9; 8], &[1, 3], &big].concat();
        c.take(&first, now);
        assert!(c.take(&second, now).is_none());
        assert!(!c.pending.contains_key(&[9; 8]), "a message over the cap is dropped");
        assert_eq!(c.bytes, 0);
        assert!(gelf_text(&vec![b'{'; MAX_MESSAGE + 1]).is_none(), "an oversized plain datagram");
    }

    /// D-188: messages over UDP and TCP (newline and octet-counted syslog,
    /// NUL-ended GELF) reach the spool with their format and no key.
    #[tokio::test]
    async fn messages_reach_the_spool() {
        use tokio::io::AsyncWriteExt;

        let dir = tempfile::tempdir().unwrap();
        let (spool, _) = Spool::open(
            dir.path(),
            uuid::Uuid::nil(),
            crate::telemetry::spool::Limits::default(),
            Arc::new(crate::telemetry::spool::SystemFreeDisk),
            0,
        )
        .unwrap();
        let spool = Arc::new(spool);
        let (tx, rx) = mpsc::channel(16);
        let writer = tokio::spawn(write_all(spool.clone(), rx));

        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let slots = Arc::new(Semaphore::new(4));
        let t = tokio::spawn(tcp(l, BodyFormat::Syslog, tx.clone(), spool.clone(), slots));
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"<13>api: one\n16 <13>api: two two").await.unwrap();
        s.write_all(b"\n<13>api: nul one\0<13>api: nul two\0").await.unwrap();
        s.write_all(b"\n").await.unwrap();
        drop(s);

        let u = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let uaddr = u.local_addr().unwrap();
        let g = tokio::spawn(udp(u, BodyFormat::Gelf, tx.clone(), spool.clone()));
        let sender = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        sender.send_to(br#"{"short_message":"gelf one","_service":"api"}"#, uaddr).await.unwrap();

        // Poll until three messages are buffered.
        let deadline = Instant::now() + Duration::from_secs(5);
        let floor = "<13>api: one".len() + "<13>api: two two".len() + "<13>api: nul one".len() * 2 + 20;

        while spool.buffered() < floor && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        assert!(spool.buffered() >= floor, "the messages were appended");
        t.abort();
        g.abort();
        drop(tx);
        writer.await.unwrap();
    }

    fn test_spool(dir: &std::path::Path) -> Arc<Spool> {
        let (spool, _) = Spool::open(
            dir,
            uuid::Uuid::nil(),
            crate::telemetry::spool::Limits::default(),
            Arc::new(crate::telemetry::spool::SystemFreeDisk),
            0,
        )
        .unwrap();

        Arc::new(spool)
    }

    /// Everything queued when the agent stops is written before the writer
    /// ends, across several batches.
    #[tokio::test]
    async fn queued_messages_are_written_on_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let spool = test_spool(dir.path());
        let (tx, rx) = mpsc::channel(4 * WRITE_BATCH);
        let mut total = 0;

        for i in 0..(3 * WRITE_BATCH + 7) {
            let text = format!("<13>api: message {i}");
            total += text.len();
            tx.try_send((BodyFormat::Syslog, text)).unwrap();
        }

        drop(tx);
        write_all(spool.clone(), rx).await;

        assert!(spool.buffered() >= total, "every queued message was appended");
    }

    /// An idle writer holds no blocking-pool thread: with a pool of one,
    /// other blocking work still runs while the writer waits.
    #[test]
    fn an_idle_writer_holds_no_blocking_thread() {
        let rt = tokio::runtime::Builder::new_current_thread().max_blocking_threads(1).enable_all().build().unwrap();

        rt.block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let spool = test_spool(dir.path());
            let (tx, rx) = mpsc::channel(16);
            let writer = tokio::spawn(write_all(spool, rx));
            tokio::task::yield_now().await;

            let other = tokio::time::timeout(Duration::from_secs(5), tokio::task::spawn_blocking(|| 7)).await;
            assert_eq!(other.unwrap().unwrap(), 7, "the blocking pool was free");

            drop(tx);
            writer.await.unwrap();
        });
    }
}
