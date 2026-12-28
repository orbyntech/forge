//! An SSH server that stands in for a node's sshd. It lets every
//! certificate in and answers a few made-up commands.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use forge_core::ServerId;
use forge_core::Timestamp;
use forge_core::model::SshEndpoint;
use forge_core::ports::SshEndpointRepository;
use russh::keys::{Certificate, HashAlg, PrivateKey};
use russh::server::{Auth, ChannelOpenHandle, Config, Handler, Msg, Session};
use russh::{Channel, ChannelId, Pty};

use crate::common::Harness;

/// What was asked of the node, oldest first: `<account>: <command>`, with
/// an empty command for a shell.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asked(Arc<Mutex<Vec<String>>>);

impl Asked {
    pub(crate) fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

struct Node {
    asked: Asked,
    account: String,
    /// Commands that go on until their input ends.
    reading: HashMap<ChannelId, Vec<u8>>,
    shells: Vec<ChannelId>,
}

impl Node {
    fn note(&self, command: &str) {
        self.asked.0.lock().unwrap().push(format!("{}: {command}", self.account));
    }

    fn end(session: &mut Session, channel: ChannelId, out: Vec<u8>, status: u32) -> Result<(), russh::Error> {
        session.data(channel, out)?;
        session.exit_status_request(channel, status)?;
        session.eof(channel)?;

        session.close(channel)
    }
}

impl Handler for Node {
    type Error = russh::Error;

    async fn auth_openssh_certificate(&mut self, user: &str, _: &Certificate) -> Result<Auth, Self::Error> {
        self.account = user.to_owned();
        Ok(Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)
    }

    /// `exit <n>`, `wait <seconds>`, `cat` (its input, when that ends), `sleep` (until the
    /// connection goes); anything else prints itself.
    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(data).into_owned();
        self.note(&command);
        session.channel_success(channel)?;

        match command.split_once(' ') {
            Some(("exit", n)) => Self::end(session, channel, Vec::new(), n.parse().unwrap()),
            Some(("wait", secs)) => {
                let (node, secs) = (session.handle(), secs.parse().unwrap());
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
                    let _ = node.exit_status_request(channel, 0).await;
                    let _ = node.close(channel).await;
                });

                Ok(())
            }
            _ if command == "sleep" => Ok(()),
            _ if command == "cat" => {
                self.reading.insert(channel, Vec::new());
                Ok(())
            }
            _ => Self::end(session, channel, format!("{command}\n").into_bytes(), 0),
        }
    }

    /// A shell echoes what is typed.
    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        self.note("");
        self.shells.push(channel);
        session.channel_success(channel)?;

        session.data(channel, b"$ ".to_vec())
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        if let Some(input) = self.reading.get_mut(&channel) {
            input.extend_from_slice(data);
        }

        if self.shells.contains(&channel) { session.data(channel, data.to_vec()) } else { Ok(()) }
    }

    async fn channel_eof(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        match self.reading.remove(&channel) {
            Some(input) => Self::end(session, channel, input, 0),
            None => Ok(()),
        }
    }
}

/// Starts one and makes it the SSH endpoint of `node`.
pub(crate) async fn serve(h: &Harness, node: ServerId) -> Asked {
    let key = PrivateKey::from(russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[7; 32]));
    let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
    let config =
        Arc::new(Config { keys: vec![key], auth_rejection_time: std::time::Duration::ZERO, ..Config::default() });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Asked::default();
    let noted = asked.clone();

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let node =
                Node { asked: noted.clone(), account: String::new(), reading: HashMap::new(), shells: Vec::new() };
            let config = config.clone();
            tokio::spawn(async move {
                if let Ok(session) = russh::server::run_stream(config, stream, node).await {
                    let _ = session.await;
                }
            });
        }
    });

    let endpoint = SshEndpoint {
        server_id: node,
        host: "127.0.0.1".into(),
        port,
        host_key_fingerprint: fingerprint,
        updated_at: Timestamp(1),
    };
    h.app.state.store.put_ssh_endpoint(&endpoint).await.unwrap();

    asked
}
