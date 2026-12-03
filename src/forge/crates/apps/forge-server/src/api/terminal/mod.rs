//! Browser SSH terminal.
//!
//! * `GET/PUT /api/v1/servers/{id}/ssh` — the node's SSH endpoint and pinned host key.
//! * `GET /api/v1/ssh/ca` — the user-CA public key nodes must trust.
//! * `GET /api/v1/servers/{id}/terminal?login=&cols=&rows=` — WebSocket.
//! * `GET /api/v1/servers/{id}/containers/{container_id}/shell?login=&cols=&rows=`
//!   — WebSocket: a shell inside a container (`container.exec`, D-100).
//!
//! Security: `terminal.open` is authorized on the server (MFA guardrail in
//! Cedar). Changing the endpoint or pinned host key needs `server.command`
//! (MFA) and is refused when the host or key belongs to another node or the
//! node's own agent reports other host keys. A terminal closes after
//! [`MAX_LIFETIME`], or within [`RECHECK`] of its sign-in session ending or
//! `terminal.open` being withdrawn. The socket must come from the console's origin and its first frame
//! must carry the CSRF token. Forge then signs a certificate valid for five
//! minutes whose only principal is `login`, connects with the pinned host key,
//! and relays bytes. Start and end of every session are audited.
//!
//! Frames: client → server binary = keystrokes, text = JSON control
//! (`auth`, `resize`, `ping`); server → client binary = terminal output, text =
//! JSON status (`ready`, `error`, `pong`, `closed`).
//!
//! The CLI (`forge nodes terminal|exec`, issue #5) connects with its bearer
//! token in the `Authorization` header (never the URL) and sends no `auth`
//! frame: CSRF protects cookies only. A request with both a bearer token and
//! a session cookie is refused. `GET /servers/{id}/exec?login=` runs one
//! command without a terminal: the first frame is
//! `{"type":"exec","argv":[…]}` (each argument quoted for the POSIX shell) or
//! `{"type":"exec","command":"…"}` (`forge nodes exec --shell`); output is
//! binary frames whose first byte is `1` (stdout) or `2` (stderr); stdin is
//! binary frames, `{"type":"eof"}` ends it; `{"type":"exit","code":n}` gives
//!
//! the status.
//!
//! The container shell runs through the agent link by default (D-114): the
//! node's root helper starts a Docker exec with a TTY as the image's default
//! user, and the agent relays it back ([`crate::container_exec`]). No
//! terminal account or credential is needed; the node must run Linux and an
//! agent that reports `container_exec`. With `login=` it uses the old path
//! instead: Forge connects over SSH as that account and runs
//! `sudo -n docker exec -it <container> …` on the PTY. Either way the
//! frames are the terminal's (the closing frame may add `exit_code`), it
//! authorizes `container.exec` (no MFA guardrail; D-100) and audits
//! `container.exec` / `container.exec_close`. Every open session is listed
//! in [`super::remote_sessions`] and can be revoked there.

use super::{containers, ingress, remote_sessions, sites};

mod agent_shell;
mod container;
mod open;
mod relay;
mod session;
mod ssh;

pub(crate) use agent_shell::*;
pub use container::*;
pub use open::*;
pub(crate) use relay::*;
pub(crate) use session::*;
pub use ssh::*;

#[cfg(test)]
mod exec_tests {
    use super::{exec_command, sh_quote};

    #[test]
    fn arguments_are_quoted_for_the_shell() {
        assert_eq!(sh_quote("ls"), "ls");
        assert_eq!(sh_quote("/var/log"), "/var/log");
        assert_eq!(sh_quote("a b"), "'a b'");
        assert_eq!(sh_quote(""), "''");
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
        assert_eq!(sh_quote("$(id)"), "'$(id)'");
        assert_eq!(sh_quote("x;rm -rf /"), "'x;rm -rf /'");
        let argv = Some(vec!["echo".into(), "a b".into(), "$HOME".into()]);
        assert_eq!(exec_command(argv, None).as_deref(), Ok("echo 'a b' '$HOME'"));
        assert_eq!(exec_command(None, Some("echo $HOME | wc -c".into())).as_deref(), Ok("echo $HOME | wc -c"));
        assert!(exec_command(Some(vec![]), None).is_err());
        assert!(exec_command(Some(vec!["a".into()]), Some("b".into())).is_err());
        assert!(exec_command(None, Some("a\0b".into())).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::{ShellPath, cert_principal, container_shell_command, shell_path, valid_login};

    /// D-114: SSH only when `login=` opts in; otherwise the agent path.
    #[test]
    fn the_ssh_path_needs_an_explicit_login() {
        assert_eq!(shell_path(None), ShellPath::Agent);
        assert_eq!(shell_path(Some("forgeops")), ShellPath::Ssh("forgeops".into()));
    }

    /// The container shell runs one fixed command built from a validated id.
    #[test]
    fn container_shell_command_is_fixed() {
        let c = container_shell_command("web-1");
        assert!(c.starts_with("sudo -n docker exec -it web-1 sh -c 'command -v bash"), "{c}");
        assert!(c.contains("exec bash || exec sh"));
        assert!(crate::api::containers::valid_container_id("web-1"));
        assert!(!crate::api::containers::valid_container_id("web;id"));
        assert!(!crate::api::containers::valid_container_id("-web"));
    }

    /// Security review (D-069): certificates name the node they are for.
    #[test]
    fn certificates_for_bound_nodes_name_the_node() {
        let a = "01a1d3c4-8057-76f1-a2dd-df3f6ebd2625";
        assert_eq!(cert_principal(a, "root", true), format!("forge.{a}.root"));
        assert_eq!(cert_principal(a, "root", false), "root", "older nodes keep the bare login");
    }

    #[test]
    fn login_names_are_restricted() {
        for ok in ["forgeops", "deploy_user", "a.b-c"] {
            assert!(valid_login(ok), "{ok}");
        }

        for bad in ["", "-oProxyCommand", "root;id", "a b", "x".repeat(33).as_str()] {
            assert!(!valid_login(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod fingerprint_tests {
    #[test]
    fn matches_ssh_keygen() {
        // `ssh-keygen -lf` on this key prints the expected fingerprint.
        let line = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIG6IMXb/sO2komyDPBGDGg0Y5zKVsyA4V1ev54McMNbO";
        assert_eq!(super::fingerprint(line).as_deref(), Some("SHA256:p7J4bvgA12FZ6xfsdezNTeLW4+teVuH1Esb8DL5yQYs"));
        assert!(super::fingerprint("ssh-ed25519 !!!").is_none());
    }
}
