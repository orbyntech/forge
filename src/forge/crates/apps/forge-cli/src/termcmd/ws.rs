//! The WebSocket to the server's SSH broker: TLS setup and the authenticated connect.

use std::sync::Arc;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::Target;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};

pub(crate) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

pub(crate) type Ws = WebSocketStream<Box<dyn Io>>;

fn tls_config(ca_file: Option<&str>) -> Result<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();

    for cert in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(cert);
    }

    if let Some(path) = ca_file {
        use rustls_pki_types::pem::PemObject;
        let pem = std::fs::read(path).map_err(|e| CliError::usage(format!("CA file {path}: {e}")))?;

        for c in rustls_pki_types::CertificateDer::pem_slice_iter(&pem) {
            let c = c.map_err(|e| CliError::usage(format!("CA file {path}: {e}")))?;
            roots.add(c).map_err(|e| CliError::usage(format!("CA file {path}: {e}")))?;
        }
    }

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| CliError::new(Exit::Transport, e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];

    Ok(cfg)
}

/// Opens `path` (with its query) as a WebSocket, authenticated with the bearer token.
pub(super) async fn open_ws(api: &mut Api, t: &Target, path: &str) -> Result<Ws> {
    let token = api.access_token().await?.ok_or_else(|| CliError::auth("not signed in"))?;
    ws_connect(t, &token, path).await
}

/// Opens `path` as a WebSocket with a given bearer token (for many sockets
/// from concurrent tasks, such as tunnel connections).
pub(crate) async fn ws_connect(t: &Target, token: &str, path: &str) -> Result<Ws> {
    let url = url::Url::parse(&format!("{}{path}", t.server)).map_err(|e| CliError::usage(e.to_string()))?;
    let tls = match url.scheme() {
        "https" => true,
        "http" => false,
        other => return Err(CliError::usage(format!("unsupported scheme {other}"))),
    };

    let host = url.host_str().ok_or_else(|| CliError::usage("server URL has no host"))?.to_owned();
    let port = url.port_or_known_default().unwrap_or(if tls { 443 } else { 80 });
    let mut ws_url = url.clone();
    let _ = ws_url.set_scheme(if tls { "wss" } else { "ws" });
    let mut req = ws_url.as_str().into_client_request().map_err(|e| CliError::new(Exit::Transport, e.to_string()))?;
    let auth = format!("Bearer {token}")
        .parse()
        .map_err(|_| CliError::new(Exit::Auth, "the access token is not a valid header value"))?;
    req.headers_mut().insert("authorization", auth);
    req.headers_mut().insert(
        "user-agent",
        concat!("forge-cli/", env!("CARGO_PKG_VERSION")).parse().map_err(|_| CliError::usage("user agent"))?,
    );
    let tcp = tokio::net::TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| CliError::new(Exit::Transport, format!("{host}:{port}: {e}")))?;
    let _ = tcp.set_nodelay(true);

    let stream: Box<dyn Io> = if tls {
        let name = rustls_pki_types::ServerName::try_from(host.clone())
            .map_err(|_| CliError::usage(format!("invalid server name {host}")))?;
        let conn = tokio_rustls::TlsConnector::from(Arc::new(tls_config(t.ca_file.as_deref())?));
        Box::new(conn.connect(name, tcp).await.map_err(|e| CliError::new(Exit::Transport, format!("TLS: {e}")))?)
    } else {
        Box::new(tcp)
    };

    let (ws, _) = tokio_tungstenite::client_async(req, stream).await.map_err(|e| {
        use tokio_tungstenite::tungstenite::Error as E;

        match e {
            E::Http(resp) => {
                let status = resp.status().as_u16();
                let body = resp.body().as_deref().map(String::from_utf8_lossy).unwrap_or_default().to_string();
                let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                CliError::from_http(status, v["title"].as_str(), v["detail"].as_str(), None)
            }
            other => CliError::new(Exit::Transport, other.to_string()),
        }
    })?;

    Ok(ws)
}
