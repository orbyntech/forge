//! Splits an administrator's SQL into the one statement Forge runs: a
//! `SELECT`, or `DELETE FROM <table> [WHERE <condition>]`.
//!
//! The engine parses the statement itself. This scanner only has to agree
//! with it on where strings, quoted names and comments end, so it refuses
//! the forms on which engines differ (dollar quotes, nested comments,
//! typographic quotes) instead of guessing.

/// How an engine reads strings and comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    DuckDb,
    /// Backslash escapes in every string; `#` starts a comment.
    ClickHouse,
}

/// One statement Forge can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// `SELECT` or `WITH .. SELECT`, without a closing `;`.
    Read(String),
    Delete {
        table: String,
        /// The condition: balanced brackets and no subquery, so
        /// `(<filter>)` is one expression. `None`: every row.
        filter: Option<String>,
    },
}

/// Why a statement is not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StatementError {
    #[error("write a query first")]
    Empty,
    #[error("run one statement at a time")]
    Several,
    #[error("only SELECT and DELETE run here, not {0}")]
    NotAllowed(String),
    #[error("a string, quoted name or comment is not closed")]
    Unclosed,
    #[error("{0} is not supported here")]
    Unsupported(&'static str),
    #[error("write a delete as DELETE FROM <table> WHERE <condition>")]
    DeleteForm,
    #[error("a DELETE condition cannot hold a subquery; select the values first and list them")]
    Subquery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Quoted,
    Text,
    Symbol(char),
}

#[derive(Debug, Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

/// The end of the quoted run that opens at `start`: a doubled quote stays
/// inside, and so does a backslash-escaped one with `backslash`.
fn quoted(sql: &str, start: usize, quote: char, backslash: bool) -> Result<usize, StatementError> {
    let mut chars = sql[start + quote.len_utf8()..].char_indices().peekable();
    let base = start + quote.len_utf8();

    while let Some((i, c)) = chars.next() {
        if c == '\\' && backslash {
            chars.next();
        } else if c == quote {
            if chars.peek().is_some_and(|(_, n)| *n == quote) {
                chars.next();
            } else {
                return Ok(base + i + quote.len_utf8());
            }
        }
    }

    Err(StatementError::Unclosed)
}

/// The end of the comment that starts at `at`, if one does.
fn comment(sql: &str, at: usize) -> Result<Option<usize>, StatementError> {
    let rest = &sql[at..];

    if rest.starts_with("--") {
        return Ok(Some(rest.find('\n').map_or(sql.len(), |i| at + i + 1)));
    }

    if let Some(body) = rest.strip_prefix("/*") {
        let end = body.find("*/").ok_or(StatementError::Unclosed)?;

        if body[..end].contains("/*") {
            return Err(StatementError::Unsupported("a comment inside a comment"));
        }

        return Ok(Some(at + 2 + end + 2));
    }

    Ok(None)
}

fn scan(sql: &str, dialect: Dialect) -> Result<Vec<Token>, StatementError> {
    let mut out: Vec<Token> = Vec::new();
    let mut at = 0;

    while let Some(c) = sql[at..].chars().next() {
        if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        }

        if let Some(end) = comment(sql, at)? {
            at = end;
            continue;
        }

        let (kind, end) = match c {
            '\'' => {
                // DuckDB reads backslashes only in `E'..'`.
                let escape = out.last().is_some_and(|t| t.end == at && sql[t.start..t.end].eq_ignore_ascii_case("e"));

                (Kind::Text, quoted(sql, at, c, dialect == Dialect::ClickHouse || escape)?)
            }
            '"' | '`' => (Kind::Quoted, quoted(sql, at, c, dialect == Dialect::ClickHouse)?),
            '$' => return Err(StatementError::Unsupported("`$` outside a string")),
            '#' if dialect == Dialect::ClickHouse => {
                return Err(StatementError::Unsupported("`#` outside a string"));
            }
            c if c.is_ascii_alphanumeric() || c == '_' => {
                let len = sql[at..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(sql.len() - at);

                (Kind::Word, at + len)
            }
            c if c.is_ascii() => (Kind::Symbol(c), at + 1),
            _ => return Err(StatementError::Unsupported("a non-ASCII character outside quotes")),
        };

        out.push(Token { kind, start: at, end });
        at = end;
    }

    Ok(out)
}

/// Whether brackets close in the order they open.
fn balanced(tokens: &[Token]) -> bool {
    let mut open = Vec::new();

    for t in tokens {
        match t.kind {
            Kind::Symbol('(') => open.push(')'),
            Kind::Symbol('[') => open.push(']'),
            Kind::Symbol('{') => open.push('}'),
            Kind::Symbol(c @ (')' | ']' | '}')) if open.pop() != Some(c) => return false,
            _ => {}
        }
    }

    open.is_empty()
}

/// Reads `sql` as one statement.
pub fn parse_statement(sql: &str, dialect: Dialect) -> Result<Statement, StatementError> {
    let mut tokens = scan(sql, dialect)?;

    while tokens.last().is_some_and(|t| t.kind == Kind::Symbol(';')) {
        tokens.pop();
    }

    let (Some(first), Some(last)) = (tokens.first().copied(), tokens.last().copied()) else {
        return Err(StatementError::Empty);
    };

    if tokens.iter().any(|t| t.kind == Kind::Symbol(';')) {
        return Err(StatementError::Several);
    }

    let word = |t: &Token| if t.kind == Kind::Word { sql[t.start..t.end].to_ascii_uppercase() } else { String::new() };

    match word(&first).as_str() {
        "SELECT" | "WITH" => Ok(Statement::Read(sql[first.start..last.end].to_owned())),
        "DELETE" => delete(sql, &tokens),
        _ => Err(StatementError::NotAllowed(sql[first.start..first.end].chars().take(40).collect())),
    }
}

fn delete(sql: &str, tokens: &[Token]) -> Result<Statement, StatementError> {
    let text = |t: &Token| &sql[t.start..t.end];
    let is = |t: &Token, w: &str| t.kind == Kind::Word && text(t).eq_ignore_ascii_case(w);

    let [_, from, table, rest @ ..] = tokens else { return Err(StatementError::DeleteForm) };

    let table = match table.kind {
        Kind::Word => text(table).to_owned(),
        Kind::Quoted => text(table)[1..text(table).len() - 1].to_owned(),
        _ => return Err(StatementError::DeleteForm),
    };

    if !is(from, "FROM") {
        return Err(StatementError::DeleteForm);
    }

    let filter = match rest {
        [] => None,
        [w, condition @ ..] if is(w, "WHERE") => {
            let (Some(a), Some(b)) = (condition.first(), condition.last()) else {
                return Err(StatementError::DeleteForm);
            };

            if condition.iter().any(|t| is(t, "SELECT") || is(t, "FROM") && !in_call(condition, t)) {
                return Err(StatementError::Subquery);
            }

            if !balanced(condition) {
                return Err(StatementError::DeleteForm);
            }

            Some(sql[a.start..b.end].to_owned())
        }
        _ => return Err(StatementError::DeleteForm),
    };

    Ok(Statement::Delete { table, filter })
}

/// Whether `from` sits inside brackets, as in `extract(hour FROM x)`.
fn in_call(tokens: &[Token], from: &Token) -> bool {
    let depth = tokens.iter().take_while(|t| t.start < from.start).fold(0i32, |d, t| match t.kind {
        Kind::Symbol('(') => d + 1,
        Kind::Symbol(')') => d - 1,
        _ => d,
    });

    depth > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn duck(sql: &str) -> Result<Statement, StatementError> {
        parse_statement(sql, Dialect::DuckDb)
    }

    fn del(table: &str, filter: Option<&str>) -> Result<Statement, StatementError> {
        Ok(Statement::Delete { table: table.into(), filter: filter.map(Into::into) })
    }

    #[test]
    fn reads_keep_their_text() {
        assert_eq!(duck(" select 1 ; "), Ok(Statement::Read("select 1".into())));
        assert_eq!(duck("-- note\nWITH x AS (SELECT 1) SELECT ';' FROM x -- end"), {
            Ok(Statement::Read("WITH x AS (SELECT 1) SELECT ';' FROM x".into()))
        });
    }

    #[test]
    fn deletes_are_split() {
        assert_eq!(duck("DELETE FROM app_logs"), del("app_logs", None));
        assert_eq!(duck("delete from \"app_logs\" where level = 'Debug';"), del("app_logs", Some("level = 'Debug'")));
        assert_eq!(
            duck("DELETE FROM app_logs WHERE message = 'it''s; ) --' AND (ts < 5)"),
            del("app_logs", Some("message = 'it''s; ) --' AND (ts < 5)"))
        );
        assert_eq!(duck("DELETE FROM t WHERE extract(hour FROM x) = 1"), del("t", Some("extract(hour FROM x) = 1")));
    }

    #[test]
    fn everything_else_is_refused() {
        use StatementError as E;

        assert_eq!(duck("  -- only a comment"), Err(E::Empty));
        assert_eq!(duck("select 1; drop table app_logs"), Err(E::Several));

        for sql in ["DROP TABLE app_logs", "COPY app_logs TO 'x'", "ATTACH 'x'", "PRAGMA version", "(select 1)"] {
            assert!(matches!(duck(sql), Err(E::NotAllowed(_))), "{sql}");
        }

        assert_eq!(duck("select 'open"), Err(E::Unclosed));
        assert_eq!(duck("select 1 /* open"), Err(E::Unclosed));
        assert!(matches!(duck("select /* a /* b */ 1"), Err(E::Unsupported(_))));
        assert!(matches!(duck("select $$x$$"), Err(E::Unsupported(_))));
        assert!(matches!(duck("select ‘x’"), Err(E::Unsupported(_))));
    }

    #[test]
    fn a_delete_condition_stays_one_expression() {
        use StatementError as E;

        for sql in [
            "DELETE FROM t WHERE",
            "DELETE FROM t WHERE 1) OR (1",
            "DELETE FROM t WHERE (1",
            "DELETE FROM t WHERE [1)",
            "DELETE t WHERE 1",
            "DELETE FROM t USING u WHERE 1",
            "DELETE FROM a.t WHERE 1",
            "DELETE FROM 't'",
        ] {
            assert_eq!(duck(sql), Err(E::DeleteForm), "{sql}");
        }

        assert_eq!(duck("DELETE FROM t WHERE id IN (SELECT id FROM t)"), Err(E::Subquery));
        assert!(duck("DELETE FROM t WHERE id IN (FROM t)").is_ok(), "left to the engine's own check");
    }

    #[test]
    fn dialects_differ_on_backslashes() {
        // In DuckDB the string ends at `\'`; in ClickHouse it goes on.
        let sql = r"DELETE FROM t WHERE a = '\' OR b = ' OR 1=1 --'";
        assert_eq!(duck(sql), del("t", Some(r"a = '\' OR b = ' OR 1=1 --'")));
        assert_eq!(parse_statement(sql, Dialect::ClickHouse), del("t", Some(r"a = '\' OR b = ' OR 1=1")));
        assert!(duck(r"select E'\'' ").is_ok());
        assert!(matches!(parse_statement("select 1 # x", Dialect::ClickHouse), Err(StatementError::Unsupported(_))));
    }
}
