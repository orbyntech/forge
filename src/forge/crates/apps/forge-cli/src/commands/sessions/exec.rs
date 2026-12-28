//! `forge nodes exec`: one command on a node, or on several.

use clap::Args;
use serde::Serialize;

use super::exec_run::{Done, run};
use super::gate::GateArgs;
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::{Global, connect, target};

#[derive(Args, Debug)]
pub struct ExecArgs {
    /// The node. Leave it out with `--nodes`.
    #[arg(required_unless_present = "nodes", conflicts_with = "nodes")]
    pub node: Option<String>,
    /// Several nodes, one after the other: `web-1,web-2`. They get no piped input.
    #[arg(long, value_delimiter = ',', conflicts_with_all = ["tty", "propagate_exit_code"])]
    pub nodes: Vec<String>,
    /// With `--nodes`: go on when the command fails on one of them.
    #[arg(long, requires = "nodes")]
    pub keep_going: bool,
    /// OS login. Default: your login grant's default account, else the
    /// node's first saved login you may use, else root.
    #[arg(long, short = 'l')]
    pub login: Option<String>,
    /// Run the words as one shell command line (pipes, `$VARS`) instead of an argument list.
    #[arg(long)]
    pub shell: bool,
    /// Give the command a terminal, for programs such as `top`, `vim` or `sudo` with a password.
    #[arg(long, short = 't')]
    pub tty: bool,
    /// Send the command no input. For scripts whose own input stays open.
    #[arg(long, short = 'n', conflicts_with = "tty")]
    pub no_stdin: bool,
    /// Exit with the remote command's status (default: 0 once it ran; the status is printed).
    #[arg(long)]
    pub propagate_exit_code: bool,
    #[command(flatten)]
    pub gate: GateArgs,
    /// The command and its arguments.
    #[arg(last = true, required = true)]
    pub argv: Vec<String>,
}

/// Prints a status other than 0, or ends the CLI with it.
fn finish(status: u32, propagate: bool) {
    if status == 0 {
        return;
    }

    if propagate {
        crate::exit(i32::try_from(status.min(255)).unwrap_or(255));
    }

    crate::errln!("forge: the remote command exited with status {status}");
}

/// What happened on one of several nodes, for `-o json`.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum OnNode {
    Ran(Done),
    Failed { node: String, error: String, code: String },
}

/// `forge nodes exec`: one command; stdout and stderr apart unless it gets
/// a terminal.
pub async fn exec(g: &Global, a: ExecArgs) -> Result<()> {
    if a.argv.is_empty() {
        return Err(CliError::usage("name the command after `--`, e.g. `forge nodes exec web-01 -- uptime`"));
    }

    if a.tty {
        super::exec_tty::check(g)?;
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    let Some(node) = &a.node else { return many(g, &a).await };

    let done = run(g, &t, &mut api, &a, node).await?;
    let status = done.exit_code;

    if g.output.is_machine() {
        out::result(g.output, &serde_json::to_value(done)?, None);

        if a.propagate_exit_code {
            finish(status, true);
        }
    } else {
        finish(status, a.propagate_exit_code);
    }

    Ok(())
}

/// The command on each node in turn. It fails when it failed on one.
async fn many(g: &Global, a: &ExecArgs) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let machine = g.output.is_machine();
    let nodes: Vec<&str> = a.nodes.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
    let (mut results, mut failed) = (Vec::new(), Vec::new());

    for (i, node) in nodes.iter().enumerate() {
        if !machine {
            crate::errln!("== {node}");
        }

        let ran = run(g, &t, &mut api, a, node).await;
        let ok = matches!(&ran, Ok(d) if d.exit_code == 0);

        match ran {
            Ok(done) => {
                if !machine {
                    finish(done.exit_code, false);
                }

                results.push(OnNode::Ran(done));
            }
            Err(e) => {
                if !machine {
                    crate::errln!("forge: {e}");
                }

                results.push(OnNode::Failed { node: (*node).to_owned(), error: e.message, code: e.code });
            }
        }

        if !ok {
            failed.push(*node);

            if !a.keep_going {
                let left = nodes.len() - i - 1;

                if left > 0 {
                    crate::errln!("forge: stopped; {left} node(s) were left out (--keep-going goes on)");
                }

                break;
            }
        }
    }

    if machine {
        out::result(g.output, &serde_json::to_value(&results)?, None);
    }

    if failed.is_empty() {
        return Ok(());
    }

    Err(CliError::new(Exit::General, format!("the command failed on: {}", failed.join(", ")))
        .with_code("failed_on_nodes"))
}
