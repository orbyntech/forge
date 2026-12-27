//! `forge-agent-helper`: privileged helper with a fixed allowlist.
//!
//! * `forge-agent-helper` — reads one JSON request line from stdin (one-shot).
//! * `forge-agent-helper serve [--agent-dir /var/lib/forge-agent]` — runs as
//!   root and serves requests on a Unix socket that only root and the owner of
//!   the agent's state directory (the unprivileged `forge-agent` user) may use.
//! * `forge-agent-helper pin [--agent-dir /var/lib/forge-agent]` — (root,
//!   installer) pins Forge's command key and this node's id from a fresh
//!   enrollment (D-068).
//!
//! Requests arrive as commands signed by Forge; the helper verifies them
//! against its pin and derives what to run (`forge_agent::helper_trust`).
//! Every request is validated against the closed set in
//! `forge_agent::helper::HelperRequest` (package requests against the
//! compiled-in catalog) before anything runs.

mod helper_bin;

use std::io::BufRead;

use forge_agent::helper::{HelperRequest, HelperResponse};
use forge_agent::helper_trust::{self, Trust};
use forge_core::{Clock, SystemClock};

#[cfg(unix)]
use helper_bin::serve;
use helper_bin::{Ctx, adopt_enrollment_pins, agent_dir_arg, handle, respond};

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // The self-update dry run of a staged helper (`forge-agent-helper 1.2.3`).
    if matches!(args.get(1).map(String::as_str), Some("--version" | "-V" | "version")) {
        println!("forge-agent-helper {}", forge_agent::VERSION);
        return;
    }

    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            respond(&HelperResponse::failed(e.to_string()));
            std::process::exit(1);
        }
    };

    #[cfg(target_os = "linux")]
    if args.get(1).map(String::as_str) == Some("file-worker") {
        // One file operation as a native app's account (D-083); started by
        // the helper itself with the app's uid and gid.
        std::process::exit(forge_agent::files::app_worker::worker_main(&args[2..]));
    }
    #[cfg(target_os = "linux")]
    if args.get(1).map(String::as_str) == Some("health-worker") {
        // One command health check as a native app's account (D-111);
        // started by the helper itself with the app's uid and gid.
        std::process::exit(forge_agent::health::exec::worker_main(&args[2..]));
    }
    #[cfg(unix)]
    if args.get(1).map(String::as_str) == Some("supervise") {
        let Some(spec) = args.get(2) else { std::process::exit(2) };
        if let Err(e) = rt.block_on(forge_agent::apps::supervise(spec)) {
            eprintln!("forge-agent-helper supervise: {e}");
            std::process::exit(1);
        }

        return;
    }
    // sshd `AuthorizedPrincipalsCommand` (runs as `nobody`): the one
    // principal this node accepts for the user (D-069).
    if args.get(1).map(String::as_str) == Some("ssh-principals") {
        let user = args.get(2).map_or("", String::as_str);

        // The certificate's key id (`%i`), signed by Forge's CA: names the
        // one destination of a direct tunnel (#35 phase 2).
        let key_id = args.get(3).map_or("", String::as_str);
        let node = std::fs::read_to_string(forge_agent::ssh_principals::NODE_FILE).unwrap_or_default();
        if let Some(p) = forge_agent::ssh_principals::principals_for(&node, user, key_id) {
            println!("{p}");
        }

        return;
    }

    // Installer, as root: create or keep a terminal account (D-078).
    #[cfg(unix)]
    if args.get(1).map(String::as_str) == Some("terminal-account") {
        let name = args.get(2).map_or("", String::as_str);
        let sudo = args.iter().skip(3).any(|a| a == "--sudo");

        if !rustix::process::geteuid().is_root() {
            eprintln!("forge-agent-helper terminal-account: run as root");
            std::process::exit(1);
        }

        match rt.block_on(forge_agent::terminal_accounts::ensure(name, sudo)) {
            Ok(v) => println!(
                "terminal account {name}: {}{}",
                if v["created"] == true { "created" } else { "kept" },
                if sudo { ", passwordless sudo" } else { ", no sudo" }
            ),
            Err(e) => {
                eprintln!("forge-agent-helper terminal-account: {e}");
                std::process::exit(1);
            }
        }

        return;
    }
    // Installer, as root, right after a fresh enrollment.
    if args.get(1).map(String::as_str) == Some("pin") {
        let dir = agent_dir_arg(&args);
        match helper_trust::pin_from_agent(std::path::Path::new(&dir), "installer")
            .and_then(|p| helper_trust::save_pin(&helper_trust::state_dir(), &p).map(|()| p))
        {
            Ok(p) => println!("pinned Forge's command key for server {}", p.server_id),
            Err(e) => {
                eprintln!("forge-agent-helper pin: {e}");
                std::process::exit(1);
            }
        }

        adopt_enrollment_pins(std::path::Path::new(&dir));

        return;
    }

    if args.get(1).map(String::as_str) == Some("serve") {
        #[cfg(unix)]
        {
            let dir = agent_dir_arg(&args);
            if let Err(e) = rt.block_on(serve(&dir)) {
                eprintln!("forge-agent-helper: {e}");
                std::process::exit(1);
            }
            return;
        }
        #[cfg(not(unix))]
        {
            eprintln!("forge-agent-helper: serve is not supported on this OS yet");
            std::process::exit(2);
        }
    }

    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        respond(&HelperResponse::failed("no request"));
        std::process::exit(2);
    }

    // One-shot: runs with the caller's own rights; signed requests are
    // checked against a pin if this node has one.
    let trust =
        Trust::open(&helper_trust::state_dir(), std::path::Path::new(&agent_dir_arg(&args)), false, SystemClock.now());

    let req = match HelperRequest::parse(line.trim()).and_then(|r| trust.admit(r, SystemClock.now())) {
        Ok(r) => r,
        Err(e) => {
            respond(&HelperResponse::failed(e));
            std::process::exit(2);
        }
    };

    let health = std::sync::Arc::new(forge_agent::health::exec::Runner::new(forge_agent::health::exec::state_dir()));
    let ctx = Ctx {
        health,
        #[cfg(unix)]
        containers: None,
        #[cfg(unix)]
        docker_events: forge_agent::apps::docker_ops::EventLog::default(),
        commands: forge_agent::command_log::CommandLog::default(),
    };
    let resp = rt.block_on(handle(req, None, ctx));
    respond(&resp);
    std::process::exit(i32::from(!resp.ok));
}

/// Fails when a helper command or option is missing from
/// `docs/src/content/docs/reference/cli/forge-agent-helper.md`. Keep the list
/// in step with `main` (argv is parsed by hand).
#[cfg(test)]
mod docs_coverage {
    const COMMANDS: &[&str] =
        &["serve", "pin", "ssh-principals", "supervise", "terminal-account", "file-worker", "health-worker"];
    const OPTIONS: &[&str] = &["--agent-dir", "--sudo"];

    #[test]
    fn every_command_and_option_is_documented() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../../docs/src/content/docs/reference/cli/forge-agent-helper.md");
        let doc = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} is missing: {e}", path.display()));
        let missing: Vec<&str> = COMMANDS
            .iter()
            .filter(|c| !doc.contains(&format!("## {c}")) && !doc.contains(&format!("## forge-agent-helper {c}")))
            .chain(OPTIONS.iter().filter(|o| !doc.contains(*o)))
            .copied()
            .collect();
        assert!(missing.is_empty(), "undocumented in reference/cli/forge-agent-helper.md: {missing:?}");
    }
}
