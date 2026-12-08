//! `forge`: command-line client for Orbyn Forge (GitHub issue #5).
//!
//! Connects through named **contexts** (`forge contexts add`), signs in with
//! the browser (OAuth 2.1 + PKCE, `forge auth login`) and keeps tokens in the
//! OS credential store. `--output json` gives a versioned envelope for
//! scripts and LLM agents; exit codes are documented in `error.rs`.
//! Publisher tooling (`plugins keygen|sign`) works offline.

#![allow(
    clippy::disallowed_methods,
    reason = "debt: reads the system time directly; refactor plan step C5 routes every time read through the Clock port"
)]
#![allow(
    clippy::fn_params_excessive_bools,
    reason = "debt: functions with two or more bool parameters; refactor plan step C5 (R5) replaces them with option structs or enums"
)]

mod admincmd;
mod agentscmd;
mod alertscmd;
mod alerttemplates;
mod api;
mod apicmd;
mod appspec;
mod cli;
mod cmds;
mod containercmd;
mod creds;
mod ctx;
mod deploycmd;
mod dockercmd;
#[cfg(test)]
mod docs_sync;
mod encode;
mod error;
mod filescmd;
mod history;
mod ingresscmd;
mod login;
mod logscmd;
mod networkcmd;
mod notifycmd;
mod out;
mod parity;
mod profilescmd;
mod projectcmd;
#[cfg(test)]
mod queryparity;
mod rescmd;
mod schemacheck;
mod servicefilecmd;
mod silencecmd;
mod stackdoccmd;
mod swarmcmd;
mod termcmd;
mod tunnel_direct;
mod tunnelcmd;
mod updatecmd;

/// Version of this build: `FORGE_BUILD_VERSION` at compile time (releases and
/// local test feeds), otherwise the crate version. `forge update` compares it.
pub const VERSION: &str = match option_env!("FORGE_BUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

use clap::Parser;

pub use crate::cli::*;
use crate::error::{CliError, Exit};

/// Stack for the CLI thread. Parsing the derived command tree and the large
/// `run` future overflow the 1 MiB main-thread stack of Windows in debug builds.
const STACK_BYTES: usize = 16 * 1024 * 1024;

fn main() {
    // Read while the process is still single-threaded (Unix requirement).
    out::capture_local_offset();
    let worker = std::thread::Builder::new().name("forge".into()).stack_size(STACK_BYTES).spawn(cli_main);
    match worker {
        Ok(handle) => {
            if handle.join().is_err() {
                std::process::exit(Exit::General as i32);
            }
        }
        Err(_) => cli_main(),
    }
}

fn cli_main() {
    let argv: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    history::begin(&argv);

    let cli = match Cli::try_parse_from(&argv) {
        Ok(cli) => cli,
        Err(e) => exit_unparsed(&argv, &e),
    };

    history::attach(&cli.global, matches!(cli.cmd, Cmd::History(_)));
    let fmt = cli.global.output;
    out::init(fmt, cli.global.color, cli.global.no_pager);

    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            out::error(fmt, &CliError::new(Exit::General, e.to_string()));
            exit(Exit::General as i32);
        }
    };

    watch_interrupt();

    if let Err(e) = rt.block_on(run(cli)) {
        out::error(fmt, &e);
        exit(e.exit as i32);
    }

    exit(0);
}
