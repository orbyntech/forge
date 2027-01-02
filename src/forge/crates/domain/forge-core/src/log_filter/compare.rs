//! Turns one written condition, such as `StatusCode >= 500`, into an
//! expression, by what its name stands for and what kind of value it has.

use super::FilterError;
use super::expr::{Cmp, LogExpr, Operand, PropertyName, Test, TextColumn, TimeColumn};
use super::fields::{self, Builtin};
use super::lexer::Op;
use super::moment::Moment;
use super::time_text;
use crate::log_level::{LogLevel, SENT_LEVEL, is_spelling};

const DAY_MS: i64 = 86_400_000;
/// Whole numbers from here on are not all exact as `f64`, so they are compared as text.
const EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

/// The name on the left of a condition.
#[derive(Debug, Clone)]
pub(super) struct Name {
    pub text: String,
    /// Written in double quotes: always a property.
    pub quoted: bool,
    pub at: usize,
}

/// The value on the right.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Literal {
    pub value: LiteralValue,
    /// As written, without quotes.
    pub raw: String,
    pub at: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum LiteralValue {
    Text,
    Number(f64),
    Bool,
    Null,
    /// Relative to now, epoch ms.
    Moment(i64),
}

impl Literal {
    pub(super) fn quoted(raw: String, at: usize) -> Self {
        Self { value: LiteralValue::Text, raw, at }
    }

    /// `now()` or `now() - 1h`.
    pub(super) fn moment(m: Moment, at: usize) -> Self {
        Self { value: LiteralValue::Moment(m.at), raw: m.raw, at }
    }

    /// A value without quotes: a number, `true`, `false`, `null`, else text.
    pub(super) fn bare(raw: String, at: usize) -> Self {
        let digits = raw.strip_prefix('-').unwrap_or(&raw);
        let padded = digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.");
        let plain = !padded && digits.chars().all(|c| c.is_ascii_digit() || c == '.');

        let value = match time_text::number(&raw).filter(|_| plain) {
            Some(n) => LiteralValue::Number(n),
            None if raw.eq_ignore_ascii_case("true") || raw.eq_ignore_ascii_case("false") => LiteralValue::Bool,
            None if raw.eq_ignore_ascii_case("null") => LiteralValue::Null,
            None => LiteralValue::Text,
        };

        Self { value, raw, at }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Predicate {
    Compare(Op, Literal),
    In(Vec<Literal>),
    Between(Literal, Literal),
    Like(Literal),
    Contains(Literal),
    StartsWith(Literal),
    EndsWith(Literal),
    Exists,
}

/// What a name reads.
#[derive(Debug, Clone)]
enum Target {
    Property(PropertyName),
    Builtin(Builtin),
}

/// The expression for `name predicate`. `negated` is the `NOT` of `NOT IN`,
/// `NOT LIKE` and the like: as `!=`, it asks for a value that differs, so an
/// event without the property does not match.
pub(super) fn build(
    name: &Name,
    predicate: &Predicate,
    negated: bool,
    utc_offset_min: i32,
) -> Result<LogExpr, FilterError> {
    let cx = Context { name, utc_offset_min };
    let builtin = fields::builtin(name.text.strip_prefix('@').unwrap_or(&name.text));

    if name.quoted {
        return cx.condition(&Target::Property(property(&name.text, false)), predicate, negated);
    }

    if name.text.starts_with('@') {
        let builtin = builtin.ok_or_else(|| {
            FilterError::new(name.at, format!("`{}` is not a built-in name; they are {}", name.text, fields::NAMES))
        })?;

        return cx.condition(&Target::Builtin(builtin), predicate, negated);
    }

    let prop = property(&name.text, true);
    let own = cx.condition(&Target::Property(prop.clone()), predicate, negated);
    let Some(builtin) = builtin else { return own };

    // The event's own property of that name wins over the built-in one.
    let has = LogExpr::Value(Operand::Property(prop), Test::Exists);
    let other = cx.condition(&Target::Builtin(builtin), predicate, negated)?;

    Ok(LogExpr::Any(vec![
        LogExpr::All(vec![has.clone(), own?]),
        LogExpr::All(vec![LogExpr::Not(Box::new(has)), other]),
    ]))
}

pub(super) fn property(name: &str, dotted: bool) -> PropertyName {
    let steps: Vec<String> = name.split('.').map(str::to_owned).collect();
    let nested = dotted && steps.len() > 1 && steps.iter().all(|s| !s.is_empty());

    PropertyName { name: name.to_owned(), path: if nested { steps } else { Vec::new() } }
}

struct Context<'a> {
    name: &'a Name,
    utc_offset_min: i32,
}

impl Context<'_> {
    fn condition(&self, target: &Target, predicate: &Predicate, negated: bool) -> Result<LogExpr, FilterError> {
        if negated {
            let inner = self.condition(target, predicate, false)?;
            return Ok(LogExpr::All(vec![exists(target), LogExpr::Not(Box::new(inner))]));
        }

        match predicate {
            Predicate::Exists => Ok(exists(target)),
            Predicate::Compare(Op::Eq, l) if l.value == LiteralValue::Null => {
                Ok(LogExpr::Not(Box::new(exists(target))))
            }
            Predicate::Compare(Op::Ne, l) if l.value == LiteralValue::Null => Ok(exists(target)),
            Predicate::Compare(Op::Ne, l) => self.condition(target, &Predicate::Compare(Op::Eq, l.clone()), true),
            Predicate::Compare(Op::Eq, l) => self.compare(target, Cmp::Eq, l),
            Predicate::Compare(Op::Lt, l) => self.compare(target, Cmp::Lt, l),
            Predicate::Compare(Op::Le, l) => self.compare(target, Cmp::Le, l),
            Predicate::Compare(Op::Gt, l) => self.compare(target, Cmp::Gt, l),
            Predicate::Compare(Op::Ge, l) => self.compare(target, Cmp::Ge, l),
            Predicate::In(list) => {
                let any: Result<_, _> = list.iter().map(|l| self.compare(target, Cmp::Eq, l)).collect();
                Ok(LogExpr::Any(any?))
            }
            Predicate::Between(low, high) => {
                Ok(LogExpr::All(vec![self.compare(target, Cmp::Ge, low)?, self.compare(target, Cmp::Le, high)?]))
            }
            Predicate::Like(l) => self.pattern(target, l, Test::Like(clean_pattern(&l.raw))),
            Predicate::Contains(l) => self.pattern(target, l, Test::Contains(l.raw.to_lowercase())),
            Predicate::StartsWith(l) => self.pattern(target, l, Test::Like(format!("{}%", literal_pattern(&l.raw)))),
            Predicate::EndsWith(l) => self.pattern(target, l, Test::Like(format!("%{}", literal_pattern(&l.raw)))),
        }
    }

    fn compare(&self, target: &Target, cmp: Cmp, l: &Literal) -> Result<LogExpr, FilterError> {
        match target {
            Target::Property(p) => Ok(LogExpr::Value(Operand::Property(p.clone()), self.test(cmp, l)?)),
            Target::Builtin(Builtin::Level) => level(cmp, l),
            Target::Builtin(Builtin::EventType) => event_type(cmp, l),
            Target::Builtin(Builtin::Time(column)) => self.time(*column, cmp, l),
            Target::Builtin(Builtin::Place(kind)) => Ok(LogExpr::Place(*kind, any_case(self.test(cmp, l)?))),
            Target::Builtin(Builtin::Text(c @ (TextColumn::Source | TextColumn::Stream))) => {
                Ok(LogExpr::Value(Operand::Column(*c), any_case(self.test(cmp, l)?)))
            }
            Target::Builtin(Builtin::Text(c)) => Ok(LogExpr::Value(Operand::Column(*c), self.test(cmp, l)?)),
        }
    }

    /// The test of a value read as text, by the kind of the literal.
    fn test(&self, cmp: Cmp, l: &Literal) -> Result<Test, FilterError> {
        let quoted_number = || time_text::number(&l.raw).map(|n| Test::Number(cmp, n));

        Ok(match (&l.value, cmp) {
            (LiteralValue::Number(n), Cmp::Eq) if n.abs() >= EXACT_INTEGER => Test::Equals(l.raw.clone()),
            (LiteralValue::Number(n), _) => Test::Number(cmp, *n),
            (LiteralValue::Moment(ms), _) => Test::Time(cmp, *ms),
            (LiteralValue::Bool, Cmp::Eq) => Test::Equals(l.raw.to_ascii_lowercase()),
            (LiteralValue::Text, Cmp::Eq) => Test::Equals(l.raw.clone()),
            (LiteralValue::Text, _) => match time_text::parse(&l.raw, self.utc_offset_min) {
                Some(ms) => Test::Time(cmp, ms),
                None => quoted_number().unwrap_or_else(|| Test::Order(cmp, l.raw.clone())),
            },
            (LiteralValue::Bool | LiteralValue::Null, _) => {
                return Err(FilterError::new(l.at, format!("`{}` can only be compared with = or !=", l.raw)));
            }
        })
    }

    fn time(&self, column: TimeColumn, cmp: Cmp, l: &Literal) -> Result<LogExpr, FilterError> {
        let at = match l.value {
            LiteralValue::Moment(ms) => Some(ms),
            LiteralValue::Number(_) => l.raw.parse::<i64>().ok(),
            _ => time_text::parse(&l.raw, self.utc_offset_min),
        };

        let at = at.ok_or_else(|| self.wants_a_date(l))?;

        // A day without a time stands for all of it.
        let day = l.raw.trim().len() == 10 && l.value == LiteralValue::Text;

        Ok(match (cmp, day) {
            (Cmp::Eq, true) => {
                LogExpr::All(vec![LogExpr::Time(column, Cmp::Ge, at), LogExpr::Time(column, Cmp::Lt, at + DAY_MS)])
            }
            (Cmp::Le, true) => LogExpr::Time(column, Cmp::Lt, at + DAY_MS),
            (Cmp::Gt, true) => LogExpr::Time(column, Cmp::Ge, at + DAY_MS),
            _ => LogExpr::Time(column, cmp, at),
        })
    }

    fn wants_a_date(&self, l: &Literal) -> FilterError {
        FilterError::new(
            l.at,
            format!("`{}` needs a date such as '2026-10-16' or '2026-10-16 08:30', or now() - 1h", self.name.text),
        )
    }

    /// `LIKE`, `CONTAINS`, `STARTS WITH` and `ENDS WITH`.
    fn pattern(&self, target: &Target, l: &Literal, test: Test) -> Result<LogExpr, FilterError> {
        if matches!(l.value, LiteralValue::Moment(_)) {
            return Err(FilterError::new(l.at, "now() can be compared with =, <, >, <= and >=, or BETWEEN"));
        }

        match target {
            Target::Property(p) => Ok(LogExpr::Value(Operand::Property(p.clone()), test)),
            Target::Builtin(Builtin::Text(c)) => Ok(LogExpr::Value(Operand::Column(*c), test)),
            Target::Builtin(Builtin::Place(kind)) => Ok(LogExpr::Place(*kind, test)),
            Target::Builtin(Builtin::Level) => {
                let known = LogLevel::ALL.into_iter().filter(|level| test.matches(Some(level.as_str()))).collect();

                Ok(LogExpr::Any(vec![LogExpr::Levels(known), sent_level(test)]))
            }
            Target::Builtin(Builtin::Time(_)) => Err(self.wants_a_date(l)),
            Target::Builtin(Builtin::EventType) => Err(wants_an_event_type(l)),
        }
    }
}

fn exists(target: &Target) -> LogExpr {
    match target {
        Target::Property(p) => LogExpr::Value(Operand::Property(p.clone()), Test::Exists),
        Target::Builtin(Builtin::Text(c)) => LogExpr::Value(Operand::Column(*c), Test::Exists),
        Target::Builtin(Builtin::Place(kind)) => LogExpr::Place(*kind, Test::Exists),
        // Every event has a level, a type and its times.
        Target::Builtin(Builtin::Level | Builtin::EventType | Builtin::Time(_)) => LogExpr::All(Vec::new()),
    }
}

/// Levels compare by severity: `@Level >= 'Warning'`. Another name is one of
/// the application's own, which has no place in that order. `Notice` and the
/// like are both: `=` finds the name, the order takes the level it counts as.
fn level(cmp: Cmp, l: &Literal) -> Result<LogExpr, FilterError> {
    if cmp == Cmp::Eq && !is_spelling(&l.raw) {
        return Ok(sent_level(any_case(Test::Equals(l.raw.clone()))));
    }

    match LogLevel::parse_lenient(&l.raw) {
        Some(want) => Ok(LogExpr::Levels(LogLevel::ALL.into_iter().filter(|level| cmp.holds(level, &want)).collect())),
        None => {
            let names: Vec<&str> = LogLevel::ALL.iter().map(|level| level.as_str()).collect();
            let text =
                format!("`{}` has no place among the levels {}; compare it with = or !=", l.raw, names.join(", "));

            Err(FilterError::new(l.at, text))
        }
    }
}

/// A test of the level name the application sent.
fn sent_level(test: Test) -> LogExpr {
    LogExpr::Value(Operand::Property(property(SENT_LEVEL, false)), test)
}

fn event_type(cmp: Cmp, l: &Literal) -> Result<LogExpr, FilterError> {
    match u32::from_str_radix(&l.raw, 16) {
        Ok(t) if cmp == Cmp::Eq && l.raw.len() <= 8 => Ok(LogExpr::EventType(t)),
        _ => Err(wants_an_event_type(l)),
    }
}

fn wants_an_event_type(l: &Literal) -> FilterError {
    FilterError::new(l.at, "`@EventType` is compared with = and the 8 characters an event shows")
}

/// Names of services and nodes, sources and streams compare in any case.
fn any_case(test: Test) -> Test {
    match test {
        Test::Equals(text) => Test::Like(literal_pattern(&text)),
        other => other,
    }
}

/// A `LIKE` pattern that matches `text` itself.
fn literal_pattern(text: &str) -> String {
    let mut out = String::new();

    for c in text.to_lowercase().chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }

        out.push(c);
    }

    out
}

/// A written pattern in lower case, where `\` only comes before `%`, `_` or
/// another `\`: engines disagree about any other use.
fn clean_pattern(pattern: &str) -> String {
    let mut out = String::new();
    let lower = pattern.to_lowercase();
    let mut chars = lower.chars().peekable();

    while let Some(c) = chars.next() {
        out.push(c);

        if c == '\\' {
            out.push(chars.next_if(|n| matches!(n, '%' | '_' | '\\')).unwrap_or('\\'));
        }
    }

    out
}
