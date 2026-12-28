//! Splits a shell line into its commands. It knows plain words, quotes and
//! the operators between commands; anything else makes the line unknown.

/// The commands of a line, and why they may not be all there is.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Read {
    pub(super) commands: Vec<Vec<String>>,
    pub(super) doubt: Option<&'static str>,
}

struct Splitter {
    out: Read,
    words: Vec<String>,
    word: String,
    /// Whether a word has started; quotes can make an empty one.
    started: bool,
}

impl Splitter {
    fn doubt(&mut self, why: &'static str) {
        self.out.doubt.get_or_insert(why);
    }

    fn end_word(&mut self) {
        if std::mem::take(&mut self.started) {
            self.words.push(std::mem::take(&mut self.word));
        }
    }

    fn end_command(&mut self) {
        self.end_word();

        if !self.words.is_empty() {
            self.out.commands.push(std::mem::take(&mut self.words));
        }
    }

    fn push(&mut self, c: char) {
        self.started = true;
        self.word.push(c);
    }
}

const SUBSTITUTED: &str = "the shell fills in a part of it (`$`, `` ` ``)";

/// Reads `line` as `sh` would, as far as that needs no knowledge of the node.
pub(super) fn split(line: &str) -> Read {
    let mut s = Splitter { out: Read::default(), words: Vec::new(), word: String::new(), started: false };
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => s.end_word(),
            '\n' | ';' => s.end_command(),
            '|' | '&' => {
                if chars.peek() == Some(&c) {
                    chars.next();
                } else if c == '&' {
                    s.doubt("it leaves a program running in the background (`&`)");
                }

                s.end_command();
            }
            '\'' => {
                s.started = true;

                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => s.word.push(c),
                        None => {
                            s.doubt("a quote is not closed");
                            break;
                        }
                    }
                }
            }
            '"' => double_quoted(&mut chars, &mut s),
            '\\' => match chars.next() {
                // The shell drops both: the line goes on.
                Some('\n') => {}
                Some(c) => s.push(c),
                None => s.doubt("it ends with a `\\`"),
            },
            '$' | '`' => {
                s.doubt(SUBSTITUTED);
                s.end_command();
            }
            '(' | ')' | '{' | '}' => {
                s.doubt("it groups commands or expands braces");
                s.end_command();
            }
            '<' | '>' => {
                s.doubt("it reads or writes files with `<` or `>`");
                s.end_word();
            }
            '*' | '?' | '[' | ']' | '~' => {
                s.doubt("the shell replaces a part of it with file names");
                s.push(c);
            }
            '#' if !s.started => {
                // A comment, up to the end of the line.
                while chars.next_if(|c| *c != '\n').is_some() {}
            }
            c if c.is_control() => {
                s.doubt("it has control characters");
                s.end_word();
            }
            c => s.push(c),
        }
    }

    s.end_command();

    s.out
}

fn double_quoted(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, s: &mut Splitter) {
    s.started = true;

    loop {
        match chars.next() {
            Some('"') => return,
            Some('\\') => match chars.next() {
                Some('\n') => {}
                Some(c @ ('"' | '\\' | '$' | '`')) => s.word.push(c),
                Some(c) => {
                    s.word.push('\\');
                    s.word.push(c);
                }
                None => return s.doubt("a quote is not closed"),
            },
            Some(c @ ('$' | '`')) => {
                s.doubt(SUBSTITUTED);
                s.word.push(c);
            }
            Some(c) => s.word.push(c),
            None => return s.doubt("a quote is not closed"),
        }
    }
}
