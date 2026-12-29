//! Splits a search into words, quoted strings, brackets and operators.

use super::FilterError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Tok {
    /// Text without quotes: a name, a keyword, a value or a word to find.
    Word(String),
    /// Text in single or double quotes, unescaped.
    Quoted {
        text: String,
        double: bool,
    },
    Op(Op),
    Open,
    Close,
    Comma,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub tok: Tok,
    /// The 0-based character it starts at.
    pub at: usize,
}

struct Lexer {
    chars: Vec<char>,
    i: usize,
}

/// The tokens of `input`, and what stopped the reading before its end.
pub(super) fn lex(input: &str) -> (Vec<Token>, Option<FilterError>) {
    let mut lx = Lexer { chars: input.chars().collect(), i: 0 };
    let mut out: Vec<Token> = Vec::new();

    loop {
        lx.skip_space();
        let at = lx.i;
        let Some(c) = lx.peek(0) else { return (out, None) };
        let value = matches!(out.last(), Some(Token { tok: Tok::Op(_), .. }));

        let tok = match c {
            '(' => lx.one(Tok::Open),
            ')' => lx.one(Tok::Close),
            ',' if !value => lx.one(Tok::Comma),
            '"' | '\'' => match lx.quoted(c) {
                Some(text) => Tok::Quoted { text, double: c == '"' },
                None => return (out, Some(FilterError::new(at, format!("this {c} has no closing {c}")))),
            },
            _ => match lx.operator() {
                Some(op) => Tok::Op(op),
                None => Tok::Word(lx.word(value)),
            },
        };

        out.push(Token { tok, at });
    }
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.i + ahead).copied()
    }

    fn skip_space(&mut self) {
        while self.peek(0).is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn one(&mut self, tok: Tok) -> Tok {
        self.i += 1;
        tok
    }

    fn operator(&mut self) -> Option<Op> {
        let (op, len) = match (self.peek(0)?, self.peek(1)) {
            ('=', Some('=')) => (Op::Eq, 2),
            ('=', _) => (Op::Eq, 1),
            ('!', Some('=')) | ('<', Some('>')) => (Op::Ne, 2),
            ('<', Some('=')) => (Op::Le, 2),
            ('<', _) => (Op::Lt, 1),
            ('>', Some('=')) => (Op::Ge, 2),
            ('>', _) => (Op::Gt, 1),
            _ => return None,
        };

        self.i += len;

        Some(op)
    }

    /// The text up to the closing `quote`. A doubled quote stands for itself,
    /// as in SQL; between double quotes `\` does too, as in older searches.
    fn quoted(&mut self, quote: char) -> Option<String> {
        let mut text = String::new();
        self.i += 1;

        loop {
            let c = self.peek(0)?;
            self.i += 1;

            match c {
                '\\' if quote == '"' => {
                    text.push(self.peek(0)?);
                    self.i += 1;
                }
                c if c == quote && self.peek(0) == Some(quote) => {
                    text.push(quote);
                    self.i += 1;
                }
                c if c == quote => return Some(text),
                c => text.push(c),
            }
        }
    }

    /// A run of text. After an operator (`value`) only a space or the bracket
    /// that closes a group ends it, so `Path=/a?b=c,d` is one value.
    fn word(&mut self, value: bool) -> String {
        let mut text = String::new();
        let mut open = 0usize;

        while let Some(c) = self.peek(0).filter(|c| !c.is_whitespace()) {
            match c {
                // `now()` is one word anywhere, as in `BETWEEN now() - 2h AND now()`.
                '(' if !value && text.eq_ignore_ascii_case("now") && self.peek(1) == Some(')') => {}
                '(' if value => open += 1,
                ')' if value && open > 0 => open -= 1,
                ')' if text.eq_ignore_ascii_case("now(") => {}
                '(' | ')' => break,
                ',' | '=' | '<' | '>' if !value => break,
                '!' if !value && self.peek(1) == Some('=') => break,
                _ => {}
            }

            text.push(c);
            self.i += 1;
        }

        text
    }
}
