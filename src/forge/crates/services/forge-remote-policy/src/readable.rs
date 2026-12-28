//! Commands as an approver must see them.
//!
//! A character that cannot be seen, or that turns the direction of the text
//! around, makes a command look like another one.

/// A text with every character that cannot be seen written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readable {
    pub text: String,
    /// Whether it holds hidden characters, or words that mix Latin letters
    /// with letters of another script that look like them.
    pub unusual: bool,
}

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
        || (c.is_whitespace() && c != ' ')
}

/// Whether a word mixes ASCII letters with letters from beyond the Latin
/// blocks, such as a Cyrillic `а` in `cаt`.
fn mixed(word: &str) -> bool {
    let foreign = |c: char| c.is_alphabetic() && c >= '\u{370}' && !('\u{1e00}'..='\u{1eff}').contains(&c);

    word.contains(|c: char| c.is_ascii_alphabetic()) && word.contains(foreign)
}

/// Writes hidden characters as `\n`, `\t` or `\u{202e}`.
#[must_use]
pub fn readable(text: &str) -> Readable {
    let mut out = String::with_capacity(text.len());
    let mut unusual = text.split(|c: char| !c.is_alphanumeric()).any(mixed);

    for c in text.chars() {
        if hidden(c) {
            // Line breaks and tabs are common in scripts, so they are
            // written out without a warning.
            unusual |= !matches!(c, '\n' | '\t');
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }

    Readable { text: out, unusual }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_written_out() {
        let r = readable("rm -rf /tmp/\u{202e}txt.x");
        assert_eq!((r.text.as_str(), r.unusual), ("rm -rf /tmp/\\u{202e}txt.x", true));

        let r = readable("cat a\nrm b");
        assert_eq!((r.text.as_str(), r.unusual), ("cat a\\nrm b", false));
        assert!(readable("systemctl\u{a0}stop nginx").unusual, "a space that is none");
    }

    #[test]
    fn letters_that_look_alike_are_flagged() {
        assert!(readable("c\u{430}t /etc/hosts").unusual);
        assert!(!readable("cat /srv/\u{442}\u{435}\u{441}\u{442}").unusual, "a whole word in Cyrillic");
        assert!(!readable("cat /srv/caf\u{e9}").unusual);
    }
}
