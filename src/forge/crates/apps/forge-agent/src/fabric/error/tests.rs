use super::*;
use crate::error::seen;

/// Every variant but the ones that wrap a live error (`Join`, `Http`).
fn cases() -> Vec<(FabricError, &'static str, Option<RefusalCode>, String)> {
    let io_err = || io::Error::from_raw_os_error(2);
    let gone = io_err().to_string();
    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let bad_json = json().to_string();
    let request = || http::Request::builder().uri("bad uri").body(()).unwrap_err();
    let bad_request = request().to_string();
    let net = |s: &str| s.parse::<Cidr>().unwrap();
    let s = String::from;
    let tool = |out: &str| Box::new(FabricError::ProgramFailed { output: out.to_owned() });
    let unsupported = Some(RefusalCode::Unsupported);
    let in_use = "network forge-x has 2 containers on subnet 10.64.9.0/24; redeploy stacks to move to 10.64.12.0/24";
    let install = "could not install wireguard-tools: dnf: boom (on RHEL-like nodes it may need the EPEL repository)";
    let too_old = "docker 28.0 or newer is needed for the cluster container network (found 27.5.1)";
    let busy = format!("/etc/hosts: {gone} (another program, such as antivirus, may hold the file)");

    vec![
        (FabricError::Rejected(s("invalid interface")), "Invalid", None, s("invalid interface")),
        (FabricError::spawn("wg", io_err()), "IoAt", None, format!("wg: {gone}")),
        (FabricError::CommandTimedOut { cmd: s("wg-quick") }, "Tool", None, s("wg-quick: timed out")),
        (FabricError::FirewallTimedOut { program: s("iptables") }, "Tool", None, s("iptables timed out")),
        (
            FabricError::CommandFailed { command: s("ip link show x"), output: s("no such device") },
            "Tool",
            None,
            s("ip link show x: no such device"),
        ),
        (FabricError::ProgramFailed { output: s("refused") }, "Tool", None, s("refused")),
        (FabricError::file("/etc/hosts", io_err()), "IoAt", None, format!("/etc/hosts: {gone}")),
        (
            FabricError::Winget(tool("no source")),
            "Tool",
            None,
            s("installing WireGuard for Windows with winget failed: no source"),
        ),
        (FabricError::WireGuardInstall { last: s("dnf: boom") }, "Tool", None, s(install)),
        (FabricError::WgStillMissing, "Tool", None, s("WireGuard was installed but `wg` is still not available")),
        (FabricError::WireGuardMissing, "Unsupported", None, s("WireGuard is not installed yet")),
        (FabricError::BadPublicKey(s("not a WireGuard public key")), "Failed", None, s("not a WireGuard public key")),
        (
            FabricError::RelayNeedsLinux,
            "Unsupported",
            None,
            s("this node was chosen as a relay, but relaying needs a Linux node"),
        ),
        (FabricError::NetworkNeedsLinux, "Unsupported", unsupported, s("container networks need a Linux node")),
        (FabricError::DockerTooOld { version: s("27.5.1") }, "Unsupported", unsupported, s(too_old)),
        (FabricError::NoDocker, "Unsupported", unsupported, s("Docker is not installed on this node")),
        (
            FabricError::SubnetOverlap { other: s("shop"), used: net("10.64.0.0/16"), subnet: net("10.64.12.0/24") },
            "Failed",
            None,
            s("Docker network shop already uses 10.64.0.0/16, which overlaps 10.64.12.0/24"),
        ),
        (
            FabricError::SubnetInUse {
                name: s("forge-x"),
                count: 2,
                old: s("10.64.9.0/24"),
                subnet: net("10.64.12.0/24"),
            },
            "Failed",
            None,
            s(in_use),
        ),
        (
            FabricError::IpAddrJson { iface: s("forgex"), source: json() },
            "Failed",
            None,
            format!("ip addr forgex: {bad_json}"),
        ),
        (
            FabricError::OutsideInterface { subnet: net("10.64.12.0/24"), iface: s("forgex") },
            "Failed",
            None,
            s("10.64.12.0/24 is not inside the addresses of forgex"),
        ),
        (FabricError::IpForward(io_err()), "Failed", None, format!("ip_forward: {gone}")),
        (
            FabricError::NetworkInUse { name: s("forge-x"), containers: s("web-1, db-1") },
            "Failed",
            None,
            s("network forge-x still has containers attached: web-1, db-1"),
        ),
        (FabricError::HostsLockPoisoned, "Failed", None, s("hosts file lock poisoned")),
        (
            FabricError::NameOutsideSuffix { name: s("a.example"), tail: s(".local") },
            "Invalid",
            None,
            s("`a.example` does not end in `.local`"),
        ),
        (
            FabricError::ZoneOutsideSuffix { zone: s("example.com"), suffix: s("local") },
            "Invalid",
            None,
            s("zone example.com is outside .local"),
        ),
        (FabricError::TooManyRecords, "Invalid", None, s("too many records")),
        (
            FabricError::RecordOutsideSuffix { name: s("a.example.com"), suffix: s("local") },
            "Invalid",
            None,
            s("record a.example.com is outside .local"),
        ),
        (
            FabricError::NotARegularFile { path: s("/etc/hosts") },
            "Invalid",
            None,
            s("/etc/hosts is not a regular file (a link?); not touching it"),
        ),
        (
            FabricError::HostsTooLarge { path: s("/etc/hosts"), len: 20, max: 10 },
            "Invalid",
            None,
            s("/etc/hosts is 20 bytes, over the 10-byte limit; not touching it"),
        ),
        (
            FabricError::HostsGrew { path: s("/etc/hosts"), max: 10 },
            "Invalid",
            None,
            s("/etc/hosts is over the 10-byte limit; not touching it"),
        ),
        (
            FabricError::HostsNotUtf8 { path: s("/etc/hosts") },
            "Invalid",
            None,
            s("/etc/hosts is not UTF-8 text; not touching it"),
        ),
        (FabricError::HostsBusy { last: format!("/etc/hosts: {gone}") }, "Busy", None, busy),
        (FabricError::NoNginx, "Unsupported", None, s("Nginx is not installed on this node (App Store → Nginx)")),
        (
            FabricError::NoNginxGroup,
            "Unsupported",
            None,
            s("neither the www-data nor the nginx group exists; is Nginx installed?"),
        ),
        (
            FabricError::NginxTestFailed(tool("emerg: BAD")),
            "Tool",
            None,
            s("nginx -t failed; previous configuration restored:\nemerg: BAD"),
        ),
        (
            FabricError::NoKeepalived,
            "Unsupported",
            None,
            s("keepalived is not installed on this node (App Store → Keepalived)"),
        ),
        (FabricError::NoCertbot, "Unsupported", None, s("TLS needs Certbot on this node (App Store → Certbot)")),
        (
            FabricError::CertbotFailed(tool("rate limited")),
            "Tool",
            None,
            s("certbot failed (is DNS pointing at this node?):\nrate limited"),
        ),
        (
            FabricError::NoUploadedCertificate,
            "Invalid",
            None,
            s("the uploaded certificate was not sent with the command"),
        ),
        (FabricError::NotAcme, "Invalid", None, s("only Let's Encrypt certificates are renewed by Forge")),
        (
            FabricError::NginxTestAfterRenewal(tool("emerg: key")),
            "Tool",
            None,
            s("nginx -t failed after renewal:\nemerg: key"),
        ),
        (FabricError::UnknownSiteAction { action: s("bogus") }, "Invalid", None, s("unknown site action `bogus`")),
        (
            FabricError::BadZone { zone: s("example.com") },
            "Invalid",
            None,
            s("invalid zone `example.com` (use example.com.)"),
        ),
        (FabricError::BadNameServers, "Invalid", None, s("name servers must be fully qualified (ns1.example.com.)")),
        (
            FabricError::NameOutsideZone { name: s("a.other.com."), zone: s("example.com.") },
            "Invalid",
            None,
            s("`a.other.com.` must be a fully qualified name inside example.com."),
        ),
        (
            FabricError::UnsupportedRecordType { rtype: s("PTR") },
            "Invalid",
            None,
            s("record type PTR is not supported"),
        ),
        (FabricError::BadTtlOrValues, "Invalid", None, s("ttl 30–604800 and 1–50 values")),
        (FabricError::MultilineValue, "Invalid", None, s("record values must be single lines")),
        (FabricError::BadRecord, "Invalid", None, s("invalid record")),
        (
            FabricError::NoPowerDns,
            "Unsupported",
            None,
            s("PowerDNS is not installed on this node (App Store → PowerDNS)"),
        ),
        (FabricError::NoPdnsUrl, "Failed", None, s("PowerDNS API URL missing")),
        (FabricError::NoPdnsKey, "Failed", None, s("PowerDNS API key missing")),
        (
            FabricError::PdnsConnect { addr: s("127.0.0.1:8081"), source: io_err() },
            "IoAt",
            None,
            format!("PowerDNS API (127.0.0.1:8081): {gone}"),
        ),
        (
            FabricError::PdnsRefused { reason: s("Conflict"), status: 409 },
            "Tool",
            None,
            s("PowerDNS: Conflict (HTTP 409)"),
        ),
        (FabricError::PdnsTimedOut, "Tool", None, s("PowerDNS did not respond")),
        (FabricError::BadIpv6Target, "Invalid", None, s("bad IPv6 target")),
        (FabricError::BadTarget, "Invalid", None, s("bad target")),
        (FabricError::BadPort { target: s("h:x") }, "Invalid", None, s("bad port in `h:x`")),
        (FabricError::InvalidTarget { target: s("-x") }, "Invalid", None, s("invalid target `-x`")),
        (FabricError::TargetCount, "Invalid", None, s("between 1 and 32 targets")),
        (FabricError::Io(io_err()), "Io", None, gone.clone()),
        (FabricError::Json(json()), "Json", None, bad_json),
        (FabricError::HttpRequest(request()), "Other", None, bad_request),
        (FabricError::Agent(AgentError::tool("Docker: conflict")), "Tool", None, s("Docker: conflict")),
    ]
}

/// Every variant reaches the control plane with the kind and text the
/// agent reported before the feature had its own type.
#[test]
fn each_variant_keeps_its_kind_and_text() {
    for (e, kind, _, text) in cases() {
        assert_eq!(e.to_string(), text);
        assert_eq!(seen(e), (kind, text));
    }
}

/// Every variant reaches the helper's answer with the refusal code and
/// text the mesh operation sent before.
#[test]
fn each_variant_keeps_its_refusal_code() {
    for (e, _, code, text) in cases() {
        let c = CommandError::from(e);

        assert_eq!((c.code, c.message), (code, text));
    }
}

/// A panicked blocking task passes through as the agent's join error.
#[tokio::test]
async fn join_errors_pass_through() {
    let join = tokio::task::spawn_blocking(|| panic!("boom")).await.unwrap_err();
    let text = join.to_string();

    assert_eq!(seen(FabricError::from(join)), ("Join", text));
}

/// A failed HTTP exchange with PowerDNS passes through as the agent's
/// HTTP error, with hyper's text.
#[tokio::test]
async fn http_errors_pass_through() {
    use hyper_util::rt::TokioIo;
    use tokio::io::AsyncWriteExt as _;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = sock.write_all(b"not http\r\n\r\n").await;
    });

    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut sender, conn) =
        hyper::client::conn::http1::handshake::<_, http_body_util::Empty<hyper::body::Bytes>>(TokioIo::new(stream))
            .await
            .unwrap();
    tokio::spawn(conn);
    let req = http::Request::builder().uri("/").body(http_body_util::Empty::new()).unwrap();
    let err = sender.send_request(req).await.unwrap_err();
    let text = err.to_string();

    assert_eq!(seen(FabricError::from(err)), ("Other", text));
}
