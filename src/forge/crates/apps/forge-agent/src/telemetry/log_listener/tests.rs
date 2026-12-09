use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use forge_proto::messages::IngestKey;
use http::{Request, StatusCode};
use http_body_util::Full;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};

use super::*;
use crate::telemetry::spool::Spool;

fn gate(keys: &[&str]) -> Gate {
    let g = Gate::default();
    g.set_keys(
        &keys
            .iter()
            .map(|k| IngestKey { hash: forge_secrets::crypto::sha256(k.as_bytes()).to_vec(), service_id: "s".into() })
            .collect::<Vec<_>>(),
    );

    g
}

async fn post(addr: SocketAddr, key: Option<&str>, body: Vec<u8>) -> StatusCode {
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp)).await.unwrap();
    tokio::spawn(conn);
    let mut req = Request::post(PATH).header(http::header::HOST, "forge-node");

    if let Some(k) = key {
        req = req.header("X-Seq-ApiKey", k);
    }

    send.send_request(req.body(Full::new(Bytes::from(body))).unwrap()).await.unwrap().status()
}

/// One request to `path` with the given headers; the status.
async fn send(addr: SocketAddr, path: &str, headers: &[(&str, &str)], body: &str) -> StatusCode {
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut tx, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp)).await.unwrap();
    tokio::spawn(conn);
    let mut req = Request::post(path).header(http::header::HOST, "forge-node");

    for (k, v) in headers {
        req = req.header(*k, *v);
    }

    tx.send_request(req.body(Full::new(Bytes::from(body.to_owned()))).unwrap()).await.unwrap().status()
}

/// Issue 5: OTLP/HTTP JSON and NDJSON reach the same spool, with the key
/// as a Bearer token or `X-Forge-Log-Key`; protobuf is refused clearly.
#[tokio::test]
async fn otlp_and_ndjson_bodies_are_spooled_with_their_format() {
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
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let (_stop, rx) = watch::channel(false);
    tokio::spawn(serve(l, spool.clone(), Arc::new(gate(&["good"])), Arc::new(Semaphore::new(8)), rx));
    let otlp = r#"{"resourceLogs":[]}"#;

    assert_eq!(send(addr, OTLP_PATH, &[], otlp).await, StatusCode::UNAUTHORIZED);
    assert_eq!(send(addr, OTLP_PATH, &[("Authorization", "Bearer good")], otlp).await, StatusCode::OK);
    let proto = [("Authorization", "Bearer good"), ("Content-Type", "application/x-protobuf")];
    assert_eq!(send(addr, OTLP_PATH, &proto, "\u{ff}\u{ff}").await, StatusCode::BAD_REQUEST, "not a request");
    assert_eq!(send(addr, OTLP_PATH, &proto, "").await, StatusCode::OK, "an empty request is valid protobuf");
    let gz = [("X-Forge-Log-Key", "good"), ("Content-Encoding", "br")];
    assert_eq!(send(addr, NDJSON_PATH, &gz, "x").await, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let nd = r#"{"level":"info","msg":"hi"}"#;
    assert_eq!(send(addr, NDJSON_PATH, &[("X-Forge-Log-Key", "good")], nd).await, StatusCode::CREATED);
    assert_eq!(send(addr, "/other", &[("X-Forge-Log-Key", "good")], nd).await, StatusCode::NOT_FOUND);
    assert!(spool.buffered() > otlp.len() + nd.len(), "both bodies appended");
}

#[test]
fn keys_come_from_three_headers() {
    let mut h = http::HeaderMap::new();
    assert_eq!(request_key(&h), None);
    h.insert("authorization", "Bearer flk_a".parse().unwrap());
    assert_eq!(request_key(&h), Some("flk_a"));
    h.insert("x-forge-log-key", "flk_b".parse().unwrap());
    assert_eq!(request_key(&h), Some("flk_b"));
    h.insert("x-seq-apikey", "flk_c".parse().unwrap());
    assert_eq!(request_key(&h), Some("flk_c"));
}

#[tokio::test]
async fn requests_are_spooled_and_refused_at_the_caps() {
    let dir = tempfile::tempdir().unwrap();
    let limits =
        crate::telemetry::spool::Limits { max_bytes: 16 * 1024 * 1024, ..crate::telemetry::spool::Limits::default() };
    let (spool, _) =
        Spool::open(dir.path(), uuid::Uuid::nil(), limits, Arc::new(crate::telemetry::spool::SystemFreeDisk), 0)
            .unwrap();
    let spool = Arc::new(spool);
    let g = Arc::new(gate(&["good"]));
    g.set_limits(Limits { max_body_bytes: 1024, ..Limits::default() });
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let (_stop, rx) = watch::channel(false);
    tokio::spawn(serve(l, spool.clone(), g.clone(), Arc::new(Semaphore::new(8)), rx));
    let clef = br#"{"@t":"2024-01-01T00:00:00Z","@mt":"hi"}"#.to_vec();
    assert_eq!(post(addr, None, clef.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(addr, Some("bad"), clef.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(addr, Some("good"), clef.clone()).await, StatusCode::CREATED);
    assert!(spool.buffered() > clef.len(), "appended unparsed");
    assert_eq!(post(addr, Some("good"), vec![b'x'; 2048]).await, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(post(addr, Some("good"), vec![0xff, 0xfe]).await, StatusCode::BAD_REQUEST);

    // At the spool's cap the app gets 429 and retries later.
    spool.set_limits(crate::telemetry::spool::Limits { max_bytes: 1, ..limits });
    assert_eq!(post(addr, Some("good"), clef).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(spool.status(0).refused_requests, 1);
}

#[test]
fn a_failing_address_is_retried_with_back_off_and_warned_about_once() {
    let mut r = Retries::default();
    let a: SocketAddr = "172.17.0.1:5341".parse().unwrap();
    let t = Instant::now();
    assert!(r.due(&a, t));
    assert!(r.failed(a, t), "the first failure is a warning");
    assert!(!r.due(&a, t + Duration::from_secs(59)) && r.due(&a, t + RETRY_FIRST));
    let mut at = t + RETRY_FIRST;
    let mut waits = Vec::new();

    for _ in 0..6 {
        assert!(!r.failed(a, at), "later failures are quiet");
        let next = r.next().unwrap();
        waits.push((next - at).as_secs());
        at = next;
    }

    assert_eq!(waits, [120, 240, 480, 900, 900, 900], "doubling, capped at 15 minutes");
    r.clear(&a);
    assert!(r.due(&a, t) && r.failed(a, t), "after a bind the next failure warns again");
}

#[test]
fn an_address_not_on_this_host_is_not_retried_until_it_changes() {
    let mut r = Retries::default();
    let gw: SocketAddr = "172.17.0.1:5341".parse().unwrap();
    let t = Instant::now();
    let absent = std::io::Error::from(std::io::ErrorKind::AddrNotAvailable);
    assert_eq!(r.on_error(gw, &absent, t), BindLog::NotHere);
    assert!(!r.due(&gw, t + Duration::from_secs(24 * 3600)), "never retried while wanted");
    assert_eq!(r.next(), None, "no timer for it");
    let busy = std::io::Error::from(std::io::ErrorKind::AddrInUse);
    let lo: SocketAddr = "127.0.0.1:5341".parse().unwrap();
    assert_eq!(r.on_error(lo, &busy, t), BindLog::Warn, "a taken port is transient");
    assert_eq!(r.on_error(lo, &busy, t + RETRY_FIRST), BindLog::Debug);

    // Docker reports another gateway: the old address is forgotten, the new one tried.
    let other: SocketAddr = "172.18.0.1:5341".parse().unwrap();
    r.keep(&[lo, other]);
    assert!(r.due(&other, t));
    r.keep(&[lo, gw]);
    assert!(r.due(&gw, t), "wanted again later: tried again");
}

/// An address that does not exist on the host (a containerised node's
/// Docker bridge) does not keep loopback from serving.
#[tokio::test]
async fn loopback_serves_while_another_address_cannot_bind() {
    let dir = tempfile::tempdir().unwrap();
    let (spool, _) = Spool::open(
        dir.path(),
        uuid::Uuid::nil(),
        crate::telemetry::spool::Limits::default(),
        Arc::new(crate::telemetry::spool::SystemFreeDisk),
        0,
    )
    .unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let lo = SocketAddr::from((Ipv4Addr::LOCALHOST, port));

    // TEST-NET-1: never assigned to this host.
    let missing = SocketAddr::from((Ipv4Addr::new(192, 0, 2, 1), port));
    let (_want_tx, want) = watch::channel(vec![missing, lo]);
    let (stop_tx, stop) = watch::channel(false);
    let task = tokio::spawn(run(Arc::new(spool), Arc::new(gate(&["good"])), want, stop));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);

    loop {
        if tokio::net::TcpStream::connect(lo).await.is_ok() {
            break;
        }

        assert!(tokio::time::Instant::now() < deadline, "loopback never listened");
        tokio::task::yield_now().await;
    }

    let clef = br#"{"@mt":"hi"}"#.to_vec();
    assert_eq!(post(lo, Some("good"), clef).await, StatusCode::CREATED);
    stop_tx.send(true).unwrap();
    task.await.unwrap();
}

#[test]
fn never_binds_a_wildcard_or_public_address() {
    let lo = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    assert_eq!(addresses(None, None), vec![lo]);
    assert_eq!(addresses(Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)), Some("::".parse().unwrap())), vec![lo]);
    assert_eq!(addresses(Some("8.8.8.8".parse().unwrap()), None), vec![lo], "the gateway must be private");
    let gw: IpAddr = "172.17.0.1".parse().unwrap();
    assert_eq!(addresses(Some(gw), None), vec![lo, SocketAddr::new(gw, PORT)]);
    let mesh: IpAddr = "100.64.0.7".parse().unwrap();
    let all = addresses(Some(gw), Some(mesh));
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|a| !a.ip().is_unspecified()));
}

#[test]
fn keys_are_checked_by_hash_and_rated_off_loopback() {
    let g = gate(&["good"]);
    let (lo, gw): (IpAddr, IpAddr) = ("127.0.0.1".parse().unwrap(), "172.17.0.1".parse().unwrap());
    let t = Instant::now();
    assert_eq!(g.admit(None, lo, t), Err(Refusal::Unauthorized));
    assert_eq!(g.admit(Some("bad"), lo, t), Err(Refusal::Unauthorized));
    assert!(g.admit(Some("good"), lo, t).is_ok());
    g.set_limits(Limits { rate_per_sec: 2, ..Limits::default() });

    for _ in 0..100 {
        assert!(g.admit(Some("good"), lo, t).is_ok(), "no cap on loopback by default");
    }

    let ok = (0..10).filter(|_| g.admit(Some("good"), gw, t).is_ok()).count();
    assert_eq!(ok, 4, "burst of twice the rate");
    assert!(g.admit(Some("good"), gw, t + Duration::from_secs(1)).is_ok(), "refills over time");
    g.set_keys(&[]);
    assert_eq!(g.admit(Some("good"), lo, t), Err(Refusal::Unauthorized), "a revoked key stops working");
}
