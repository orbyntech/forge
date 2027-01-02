//! What a command line does, as far as that can be told without guessing
//! (D-336).
//!
//! Matching text is a guard against mistakes, not a security boundary: a
//! script, an alias or an editor's shell gets around it. So a command is
//! [`Analysis::certain`] only when every part of it is a plain program with
//! plain arguments. Everything else is an unknown command. Its parts are
//! still listed as far as they can be seen, so that a strict rule finds the
//! `rm` inside `sh -c "rm -rf /srv"`.

mod launchers;
mod shell;
mod unwrap;

#[cfg(test)]
mod tests;

/// What somebody sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent<'a> {
    /// Words, each quoted for the node's shell.
    Words(&'a [String]),
    /// One line for the node's shell.
    Line(&'a str),
}

/// One program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The program's name, without its folder.
    pub program: String,
    pub args: Vec<String>,
    /// The account it runs as when `sudo` changes it.
    pub account: Option<String>,
}

impl Part {
    /// The arguments as one text, for patterns.
    #[must_use]
    pub fn arguments(&self) -> String {
        self.args.join(" ")
    }
}

/// The programs a command line starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    pub parts: Vec<Part>,
    /// Why it is an unknown command; `None` when all of it was understood.
    pub unknown: Option<&'static str>,
}

impl Analysis {
    #[must_use]
    pub const fn certain(&self) -> bool {
        self.unknown.is_none()
    }

    fn doubt(&mut self, why: &'static str) {
        self.unknown.get_or_insert(why);
    }
}

/// Lines inside lines (`sh -c "sh -c …"`) are followed this far.
const DEEPEST: usize = 4;
/// The most programs listed; a line with more is an unknown command.
const MOST_PARTS: usize = 100;

/// Takes a command line apart.
#[must_use]
pub fn analyse(sent: Sent<'_>) -> Analysis {
    let mut found = Analysis::default();

    match sent {
        Sent::Words(words) => unwrap::command(words.to_vec(), None, 0, &mut found),
        Sent::Line(line) => read_line(line, None, 0, &mut found),
    }

    if found.parts.is_empty() {
        found.doubt("there is no command in it");
    }

    found
}

fn read_line(line: &str, account: Option<&str>, depth: usize, found: &mut Analysis) {
    if depth > DEEPEST {
        return found.doubt("it starts shells inside shells");
    }

    let read = shell::split(line);

    if let Some(why) = read.doubt {
        found.doubt(why);
    }

    for words in read.commands {
        unwrap::command(words, account, depth, found);
    }
}
