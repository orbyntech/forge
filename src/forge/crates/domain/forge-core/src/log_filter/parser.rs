//! Reads the search box.
//!
//! ```text
//! or        = and { "OR" and }
//! and       = not { [ "AND" ] not }
//! not       = "NOT" not | "(" or ")" | condition | text
//! condition = name ( op value | [ "NOT" ] "IN" "(" value { "," value } ")"
//!           | [ "NOT" ] ( "LIKE" | "CONTAINS" | "STARTS WITH" | "ENDS WITH" ) value
//!           | [ "NOT" ] "BETWEEN" value "AND" value | "IS" [ "NOT" ] "NULL" )
//! value     = word | string | "now()" [ ("-" | "+") span ]
//! ```

use super::FilterError;
use super::compare::{self, Literal, Name, Predicate};
use super::expr::LogExpr;
use super::lexer::{Tok, Token, lex};
use super::moment::{ReaderClock, moment};

/// Longest search, in characters.
pub const MAX_FILTER_CHARS: usize = 4_000;
/// Most conditions and words in one search.
pub const MAX_CONDITIONS: usize = 100;
/// Deepest nesting of brackets and `NOT`.
pub const MAX_DEPTH: usize = 20;
/// A longer text without conditions, such as a pasted log line, is one phrase.
const MAX_WORDS: usize = 20;

/// Reads a search. `None` matches everything.
///
/// Text without any condition never fails: each word must occur somewhere in
/// the event, a quoted phrase as it is written. As soon as the text has a
/// condition (`Name = value`) or `AND`, `OR` or `NOT` in capitals, mistakes
/// are reported with their place.
///
/// `clock` gives `now()` and dates without an offset their meaning.
pub fn parse(input: &str, clock: ReaderClock) -> Result<Option<LogExpr>, FilterError> {
    if input.trim().is_empty() {
        return Ok(None);
    }

    if input.chars().count() > MAX_FILTER_CHARS {
        let message = format!("a search has at most {MAX_FILTER_CHARS} characters");
        return Err(FilterError::new(MAX_FILTER_CHARS, message));
    }

    let (tokens, broken) = lex(input);
    let conditions = (0..tokens.len()).any(|i| starts_condition(&tokens, i));
    let connected = tokens.iter().any(|t| matches!(&t.tok, Tok::Word(w) if matches!(w.as_str(), "AND" | "OR" | "NOT")));

    if !conditions && !connected && (broken.is_some() || tokens.len() > MAX_WORDS) {
        return Ok(words(input));
    }

    if let Some(e) = broken.or_else(|| mistyped_operator(input, &tokens)) {
        return Err(e);
    }

    let end = input.trim_end().chars().count();
    let mut parser = Parser { tokens: &tokens, i: 0, end, any_case: conditions, clock, count: 0, depth: 0 };

    match parser.whole() {
        Ok(e) => Ok(Some(e)),
        Err(_) if !conditions && !connected => Ok(words(input)),
        Err(e) => Err(e),
    }
}

/// Plain text: every word, or the whole of a long text as one phrase.
fn words(input: &str) -> Option<LogExpr> {
    let list: Vec<&str> = input.split_whitespace().map(|w| w.trim_matches('"')).filter(|w| !w.is_empty()).collect();
    if list.len() > MAX_WORDS {
        return Some(LogExpr::Text(input.trim().to_lowercase()));
    }

    let mut all: Vec<LogExpr> = list.into_iter().map(|w| LogExpr::Text(w.to_lowercase())).collect();

    match all.len() {
        0 => None,
        1 => all.pop(),
        _ => Some(LogExpr::All(all)),
    }
}

/// Whether a condition starts at token `i`: a name and an operator, or a name
/// and a keyword in capitals with what must follow it.
fn starts_condition(tokens: &[Token], i: usize) -> bool {
    let Some(name) = tokens.get(i) else { return false };
    if !can_be_name(&name.tok) {
        return false;
    }

    match tokens.get(i + 1).map(|t| &t.tok) {
        Some(Tok::Op(_)) => matches!(tokens.get(i + 2).map(|t| &t.tok), None | Some(Tok::Word(_) | Tok::Quoted { .. })),
        _ => keyword_at(tokens, i + 1, false).is_some(),
    }
}

/// Operators people type by mistake. As plain text they would find nothing
/// without a word about it.
const MISTYPED: [&str; 6] = ["===", "!==", ">==", "<==", "=!=", "<>="];
/// These also occur in text (`key => value`), so only before a number.
const MISTYPED_BEFORE_NUMBER: [&str; 2] = ["=>", "=<"];

/// The first operator after a name that is not one, such as `Status >== 500`.
fn mistyped_operator(input: &str, tokens: &[Token]) -> Option<FilterError> {
    tokens.windows(2).enumerate().find_map(|(i, pair)| {
        let [name, op] = pair else { return None };

        if !can_be_name(&name.tok) || !matches!(op.tok, Tok::Op(_)) {
            return None;
        }

        let written: String = input.chars().skip(op.at).take_while(|c| "=<>!".contains(*c)).collect();
        let value = tokens[i + 1..].iter().find(|t| !matches!(t.tok, Tok::Op(_)));
        let number = matches!(value.map(|t| &t.tok), Some(Tok::Word(w)) if w.parse::<f64>().is_ok());
        let wrong =
            MISTYPED.contains(&written.as_str()) || (number && MISTYPED_BEFORE_NUMBER.contains(&written.as_str()));

        wrong.then(|| FilterError::new(op.at, format!("`{written}` is not an operator; use =, !=, <, <=, > or >=")))
    })
}

/// Whether text can stand on the left of a condition: letters, digits, `_`,
/// `.`, `-` and a leading `@`, with at least one letter or `_`. Any other
/// name goes in double quotes.
fn can_be_name(tok: &Tok) -> bool {
    match tok {
        Tok::Quoted { text, double } => *double && !text.is_empty() && text.chars().count() <= 200,
        Tok::Word(w) => {
            let plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '-');
            let body = w.strip_prefix('@').unwrap_or(w);

            w.chars().count() <= 200
                && body.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                && body.chars().all(plain)
                && body.contains(|c: char| c.is_alphabetic() || c == '_')
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keyword {
    In,
    Like,
    Contains,
    StartsWith,
    EndsWith,
    Between,
    IsNull,
    IsNotNull,
}

/// A keyword that makes the word before it a name.
#[derive(Debug, Clone, Copy)]
struct Found {
    keyword: Keyword,
    negated: bool,
    /// The tokens it takes.
    len: usize,
}

/// The keyword at token `i`. In plain text (`any_case` off) only capitals
/// count, so `failed in (db)` stays text.
fn keyword_at(tokens: &[Token], i: usize, any_case: bool) -> Option<Found> {
    let is = |k: usize, word: &str| match tokens.get(k).map(|t| &t.tok) {
        Some(Tok::Word(w)) => w == word || (any_case && w.eq_ignore_ascii_case(word)),
        _ => false,
    };

    let value = |k: usize| matches!(tokens.get(k).map(|t| &t.tok), Some(Tok::Word(_) | Tok::Quoted { .. }));

    if is(i, "IS") {
        let negated = is(i + 1, "NOT");
        let at = i + 1 + usize::from(negated);
        let keyword = if negated { Keyword::IsNotNull } else { Keyword::IsNull };

        return is(at, "NULL").then_some(Found { keyword, negated: false, len: at + 1 - i });
    }

    let negated = is(i, "NOT");
    let at = i + usize::from(negated);
    let (keyword, words) = if is(at, "IN") && matches!(tokens.get(at + 1).map(|t| &t.tok), Some(Tok::Open)) {
        (Keyword::In, 1)
    } else if is(at, "LIKE") || is(at, "ILIKE") {
        (Keyword::Like, 1)
    } else if is(at, "CONTAINS") {
        (Keyword::Contains, 1)
    } else if is(at, "BETWEEN") {
        (Keyword::Between, 1)
    } else if is(at, "STARTS") && is(at + 1, "WITH") {
        (Keyword::StartsWith, 2)
    } else if is(at, "ENDS") && is(at + 1, "WITH") {
        (Keyword::EndsWith, 2)
    } else {
        return None;
    };

    let next = at + words;
    let complete = keyword == Keyword::In || next >= tokens.len() || value(next);

    complete.then_some(Found { keyword, negated, len: next - i })
}

struct Parser<'t> {
    tokens: &'t [Token],
    i: usize,
    /// The character after the last one, for "something is missing".
    end: usize,
    any_case: bool,
    clock: ReaderClock,
    count: usize,
    depth: usize,
}

impl Parser<'_> {
    fn whole(&mut self) -> Result<LogExpr, FilterError> {
        let e = self.or()?;

        match self.tokens.get(self.i) {
            None => Ok(e),
            Some(t) if t.tok == Tok::Close => Err(FilterError::new(t.at, "this ) has no opening (")),
            Some(t) => Err(FilterError::new(t.at, "expected AND, OR or the end of the search here")),
        }
    }

    fn at(&self) -> usize {
        self.tokens.get(self.i).map_or(self.end, |t| t.at)
    }

    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.i).map(|t| &t.tok)
    }

    fn is_word(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(w)) if w == word || (self.any_case && w.eq_ignore_ascii_case(word)))
    }

    fn take_word(&mut self, word: &str) -> bool {
        let found = self.is_word(word);
        self.i += usize::from(found);

        found
    }

    fn or(&mut self) -> Result<LogExpr, FilterError> {
        let mut parts = vec![self.and()?];

        while self.take_word("OR") {
            parts.push(self.and()?);
        }

        Ok(joined(parts, LogExpr::Any))
    }

    fn and(&mut self) -> Result<LogExpr, FilterError> {
        let mut parts = vec![self.not()?];

        // Conditions next to each other are joined by AND.
        while self.take_word("AND") || !(self.i >= self.tokens.len() || self.is_word("OR") || self.closes()) {
            parts.push(self.not()?);
        }

        Ok(joined(parts, LogExpr::All))
    }

    fn closes(&self) -> bool {
        self.peek() == Some(&Tok::Close)
    }

    fn not(&mut self) -> Result<LogExpr, FilterError> {
        let at = self.at();

        if self.take_word("NOT") {
            self.deeper(at)?;
            let e = self.not()?;
            self.depth -= 1;

            return Ok(LogExpr::Not(Box::new(e)));
        }

        if self.peek() != Some(&Tok::Open) {
            return self.condition();
        }

        self.i += 1;
        self.deeper(at)?;
        let e = self.or()?;
        self.depth -= 1;

        if !self.closes() {
            return Err(FilterError::new(at, "this ( has no closing )"));
        }

        self.i += 1;

        Ok(e)
    }

    fn deeper(&mut self, at: usize) -> Result<(), FilterError> {
        self.depth += 1;

        if self.depth > MAX_DEPTH {
            return Err(FilterError::new(at, format!("brackets and NOT go at most {MAX_DEPTH} levels deep")));
        }

        Ok(())
    }

    fn counted(&mut self, at: usize) -> Result<(), FilterError> {
        self.count += 1;

        if self.count > MAX_CONDITIONS {
            return Err(FilterError::new(at, format!("a search has at most {MAX_CONDITIONS} conditions")));
        }

        Ok(())
    }

    /// A condition, or a word or phrase to find.
    fn condition(&mut self) -> Result<LogExpr, FilterError> {
        let Some(token) = self.tokens.get(self.i) else {
            return Err(FilterError::new(self.end, "expected a condition here, such as Status = 500"));
        };

        let at = token.at;

        if ["AND", "OR"].iter().any(|w| self.is_word(w)) {
            return Err(FilterError::new(at, "expected a condition before this"));
        }

        let (text, quoted) = match &token.tok {
            Tok::Word(w) => (w.clone(), false),
            Tok::Quoted { text, double } => (text.clone(), *double),
            Tok::Op(_) => return Err(FilterError::new(at, "expected a name before this, such as Status = 500")),
            Tok::Close => return Err(FilterError::new(at, "expected a condition before this )")),
            Tok::Open | Tok::Comma => return Err(FilterError::new(at, "expected a condition here")),
        };

        self.counted(at)?;
        self.i += 1;
        let name = Name { text, quoted, at };
        let found = keyword_at(self.tokens, self.i, self.any_case);
        let operator = matches!(self.peek(), Some(Tok::Op(_)));

        if (operator || found.is_some()) && !can_be_name(&token.tok) {
            return Err(FilterError::new(
                at,
                "put a name with other characters in double quotes, such as \"my name\" = 1",
            ));
        }

        let (predicate, negated) = match (self.peek(), found) {
            (Some(Tok::Op(op)), _) => {
                let op = *op;
                self.i += 1;

                (Predicate::Compare(op, self.value("after this operator")?), false)
            }
            (_, Some(f)) => {
                self.i += f.len;

                (self.predicate(f.keyword)?, f.negated ^ (f.keyword == Keyword::IsNull))
            }
            _ if name.text.is_empty() => return Err(FilterError::new(at, "there is nothing between these quotes")),
            _ => return Ok(LogExpr::Text(name.text.to_lowercase())),
        };

        // `IS NULL` is true for an event without the property, unlike `NOT IN`.
        if matches!(predicate, Predicate::Exists) && negated {
            return Ok(LogExpr::Not(Box::new(compare::build(&name, &predicate, false, self.clock.utc_offset_min)?)));
        }

        compare::build(&name, &predicate, negated, self.clock.utc_offset_min)
    }

    fn predicate(&mut self, keyword: Keyword) -> Result<Predicate, FilterError> {
        Ok(match keyword {
            Keyword::IsNull | Keyword::IsNotNull => Predicate::Exists,
            Keyword::Like => Predicate::Like(self.value("after LIKE")?),
            Keyword::Contains => Predicate::Contains(self.value("after CONTAINS")?),
            Keyword::StartsWith => Predicate::StartsWith(self.value("after STARTS WITH")?),
            Keyword::EndsWith => Predicate::EndsWith(self.value("after ENDS WITH")?),
            Keyword::In => Predicate::In(self.list()?),
            Keyword::Between => {
                let low = self.value("after BETWEEN")?;

                if !self.take_word("AND") {
                    return Err(FilterError::new(self.at(), "BETWEEN needs AND and a second value"));
                }

                Predicate::Between(low, self.value("after AND")?)
            }
        })
    }

    fn list(&mut self) -> Result<Vec<Literal>, FilterError> {
        let open = self.at();
        let mut out = Vec::new();
        self.i += 1;

        loop {
            let at = self.at();
            out.push(self.value("in this list")?);
            self.counted(at)?;

            match self.peek() {
                Some(Tok::Comma) => self.i += 1,
                Some(Tok::Close) => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(_) => return Err(FilterError::new(self.at(), "expected , or ) in this list")),
                None => return Err(FilterError::new(open, "this ( has no closing )")),
            }
        }
    }

    fn value(&mut self, place: &str) -> Result<Literal, FilterError> {
        let at = self.at();

        if let Some(found) = moment(&self.tokens[self.i.min(self.tokens.len())..], self.clock.now) {
            let m = found?;
            self.i += m.len;

            return Ok(Literal::moment(m, at));
        }

        let literal = match self.peek() {
            Some(Tok::Word(w)) => Literal::bare(w.clone(), at),
            Some(Tok::Quoted { text, .. }) => Literal::quoted(text.clone(), at),
            _ => return Err(FilterError::new(at, format!("expected a value {place}"))),
        };

        self.i += 1;

        Ok(literal)
    }
}

/// `parts` joined, or the only part itself.
fn joined(mut parts: Vec<LogExpr>, join: impl Fn(Vec<LogExpr>) -> LogExpr) -> LogExpr {
    match parts.pop() {
        Some(only) if parts.is_empty() => only,
        Some(last) => {
            parts.push(last);
            join(parts)
        }
        None => join(parts),
    }
}
