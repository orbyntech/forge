//! Alarms about terminals and remote commands: who did something, not what
//! is broken.

use super::{Case, Plot, Todo, todo};
use crate::notify::email::icons::Icon;
use crate::notify::email::words::{Text, name};
use crate::terminal::{BREAK_GLASS, REMOTE_REQUEST, TERMINAL_COMMAND, TERMINAL_OPEN, UNRECORDED};

/// The words that differ between these alarms.
struct Event {
    fired: String,
    still: String,
    normal: String,
    meaning: String,
    todo: Vec<Todo>,
}

pub(super) fn plot(c: &Case<'_>) -> Option<Plot> {
    let who = c.p.resource.as_ref().and_then(|r| r.name.as_deref()).map(name);
    let on = who.as_ref().map_or_else(String::new, |w| format!(" on {w}"));
    let know = || todo("Do you know about this?", "If not, ask the person. The alarm page shows the terminal.");

    let e = match c.subject() {
        TERMINAL_OPEN => Event {
            fired: format!("Somebody opened a terminal{on}"),
            still: format!("A terminal is still open{on}"),
            normal: format!("The terminal{on} is closed"),
            meaning: "An alert rule asks to tell you when this happens. It does not mean that something is wrong.".into(),
            todo: vec![know()],
        },
        TERMINAL_COMMAND => Event {
            fired: format!("A command you watch was used{on}"),
            still: format!("The terminal with that command is still open{on}"),
            normal: format!("The terminal{on} is closed"),
            meaning: "Somebody typed a command that an alert rule looks for.".into(),
            todo: vec![know()],
        },
        REMOTE_REQUEST => Event {
            fired: format!("Somebody waits for your approval{on}"),
            still: format!("Somebody still waits for approval{on}"),
            normal: format!("The request{on} is closed"),
            meaning: "They can\u{2019}t go on until somebody with the right to decide says yes or no.".into(),
            todo: vec![todo("Approve or refuse it", Text::from("In the console, under ").bold("Approvals").plain("."))],
        },
        BREAK_GLASS => Event {
            fired: format!("Break-glass was used{on}"),
            still: format!("A use of break-glass{on} still needs a review"),
            normal: format!("The use of break-glass{on} was reviewed"),
            meaning: "Somebody went past the approvals, which is meant for emergencies. The alarm stays open until it is reviewed."
                .into(),
            todo: vec![todo(
                "Review it",
                Text::from("In the console, under ").bold("Approvals").plain(", then ").bold("Break-glass").plain("."),
            )],
        },
        UNRECORDED => Event {
            fired: format!("A session{on} is not recorded"),
            still: format!("A session{on} is still not recorded"),
            normal: format!("The session{on} is closed"),
            meaning: "It should be recorded, but the recording did not start or stopped.".into(),
            todo: vec![
                know(),
                todo("Check the node", "A full disk or an agent that was just updated can be the cause."),
            ],
        },
        _ => return None,
    };

    Some(Plot {
        icon: Some(Icon::SquareTerminalWhite),
        lasting: e.still.clone(),
        back: e.normal.clone(),
        watched: format!("terminals{on}"),
        happened: Text::default().bold(e.fired.clone()),
        sub: c.word().map(name),
        fired: e.fired,
        still: e.still,
        normal: e.normal,
        meaning: e.meaning.into(),
        todo: e.todo,
        label: "event",
        ..Plot::default()
    })
}
