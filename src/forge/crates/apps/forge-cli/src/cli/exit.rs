//! Exiting with history recorded, and the Ctrl-C watcher.

use crate::history;

/// Records the invocation in the history, then exits with `code`.
pub fn exit(code: i32) -> ! {
    // `process::exit` skips destructors: flush what `crate::outp!` left buffered.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let _ = std::io::Write::flush(&mut std::io::stderr());
    history::finish(code);

    std::process::exit(code)
}

/// Prints clap's message (help, version or a usage error), records it, exits.
pub(crate) fn exit_unparsed(argv: &[String], e: &clap::Error) -> ! {
    if !history::wanted_unparsed(argv) {
        history::cancel();
    }

    history::capture::tee(e.to_string().as_bytes());
    let _ = e.print();

    exit(e.exit_code())
}

/// Exit code of a command ended with Ctrl-C (128 + SIGINT, as shells report it).
const INTERRUPTED: i32 = 130;

/// Commands that handle Ctrl-C themselves get this long to finish first.
const INTERRUPT_GRACE: std::time::Duration = std::time::Duration::from_secs(1);

/// While a command is recorded, Ctrl-C still ends it but records it first
/// (exit 130 with the output so far). Runs on its own thread, so a command
/// blocked on a prompt still stops.
pub(crate) fn watch_interrupt() {
    if !history::recording() {
        return;
    }

    let spawned = std::thread::Builder::new().name("forge-interrupt".into()).spawn(|| {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };

        if rt.block_on(tokio::signal::ctrl_c()).is_ok() {
            std::thread::sleep(INTERRUPT_GRACE);
            exit(INTERRUPTED);
        }
    });

    // Without the watcher Ctrl-C keeps its default effect; nothing is lost but the entry.
    drop(spawned);
}
