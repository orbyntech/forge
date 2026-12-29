//! ClickHouse SQL of a parsed log search (D-345). It follows
//! [`LogExpr::matches`](forge_core::log_filter::LogExpr::matches): every
//! condition is 1 or 0, never NULL. Text from the search is always a query
//! parameter; only fixed SQL and generated parameter names are in the text.

use forge_core::log_filter::{LogExpr, Operand, PropertyName, Test, TextColumn, TimeColumn};

/// Collects the parameters `f0`, `f1`, ... of a search.
#[derive(Debug)]
pub(crate) struct FilterParams {
    prefix: &'static str,
    list: Vec<(String, String)>,
}

impl Default for FilterParams {
    fn default() -> Self {
        Self::named("f")
    }
}

impl FilterParams {
    /// Parameters `<prefix>0`, `<prefix>1`, ..., next to those of a search.
    pub(crate) const fn named(prefix: &'static str) -> Self {
        Self { prefix, list: Vec::new() }
    }

    fn push(&mut self, kind: &str, value: String) -> String {
        let name = format!("{}{}", self.prefix, self.list.len());
        let placeholder = format!("{{{name}:{kind}}}");
        self.list.push((name, value));

        placeholder
    }

    /// A text parameter. ClickHouse reads its value in the escaped form of
    /// its TSV format.
    fn text(&mut self, value: &str) -> String {
        let escaped = value.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r");
        self.push("String", escaped)
    }

    fn int(&mut self, value: i64) -> String {
        self.push("Int64", value.to_string())
    }

    fn list(&mut self, kind: &str, items: impl Iterator<Item = String>) -> String {
        let items: Vec<String> = items.map(|i| format!("'{i}'")).collect();
        self.push(kind, format!("[{}]", items.join(",")))
    }

    pub(crate) fn into_inner(self) -> Vec<(String, String)> {
        self.list
    }
}

/// The condition for `e`, in brackets where it needs them.
pub(crate) fn condition(e: &LogExpr, p: &mut FilterParams) -> String {
    match e {
        LogExpr::All(parts) => joined(parts, " AND ", "1", p),
        LogExpr::Any(parts) => joined(parts, " OR ", "0", p),
        LogExpr::Not(inner) => format!("(NOT {})", condition(inner, p)),
        LogExpr::Text(text) => {
            let t = p.text(text);
            format!(
                "(positionCaseInsensitiveUTF8(message, {t}) > 0 OR positionCaseInsensitiveUTF8(exception, {t}) > 0)"
            )
        }
        LogExpr::Value(operand, test) => {
            let value = operand_sql(operand, p);
            format!("ifNull({}, 0)", test_sql(&value, test, p))
        }
        LogExpr::Time(column, cmp, at) => {
            let column = match column {
                TimeColumn::Event => "ts",
                TimeColumn::Ingested => "ingest_ts",
            };

            format!("({column} {} fromUnixTimestamp64Milli({}))", cmp.as_sql(), p.int(*at))
        }
        LogExpr::Levels(levels) => {
            format!("(level IN {})", p.list("Array(String)", levels.iter().map(|l| l.as_str().to_owned())))
        }
        LogExpr::EventType(t) => format!("(event_type = {})", p.push("UInt32", t.to_string())),
        LogExpr::Services(ids) => {
            format!("ifNull(service_id IN {}, 0)", p.list("Array(UUID)", ids.iter().map(ToString::to_string)))
        }
        LogExpr::Nodes(ids) => {
            format!("ifNull(server_id IN {}, 0)", p.list("Array(UUID)", ids.iter().map(ToString::to_string)))
        }
        // The server replaces names before it asks.
        LogExpr::Place(..) => "0".into(),
    }
}

fn joined(parts: &[LogExpr], with: &str, empty: &str, p: &mut FilterParams) -> String {
    let list: Vec<String> = parts.iter().map(|e| condition(e, p)).collect();
    if list.is_empty() { empty.into() } else { format!("({})", list.join(with)) }
}

/// The operand as text; NULL when it is missing.
pub(crate) fn operand_sql(operand: &Operand, p: &mut FilterParams) -> String {
    let column = match operand {
        Operand::Property(name) => return property_sql(name, p),
        Operand::Column(TextColumn::Properties) => return "nullIf(properties, '{}')".into(),
        Operand::Column(column) => match column {
            TextColumn::Message | TextColumn::Properties => "message",
            TextColumn::Template => "message_template",
            TextColumn::Exception => "exception",
            TextColumn::TraceId => "trace_id",
            TextColumn::SpanId => "span_id",
            TextColumn::Source => "source",
            TextColumn::Stream => "stream",
            TextColumn::Container => "container_name",
            TextColumn::ContainerId => "container_id",
            TextColumn::Stack => "stack",
        },
    };

    format!("nullIf(toString({column}), '')")
}

fn property_sql(name: &PropertyName, p: &mut FilterParams) -> String {
    let whole = json_text(std::slice::from_ref(&name.name), p);
    if name.path.is_empty() { whole } else { format!("coalesce({whole}, {})", json_text(&name.path, p)) }
}

/// A string as it is, any other value as JSON, NULL when missing or `null`.
fn json_text(steps: &[String], p: &mut FilterParams) -> String {
    let keys: Vec<String> = steps.iter().map(|s| p.text(s)).collect();
    let at = format!("properties, {}", keys.join(", "));

    format!(
        "multiIf(JSONType({at}) = 'String', JSONExtractString({at}), JSONType({at}) = 'Null', NULL, JSONExtractRaw({at}))"
    )
}

fn test_sql(value: &str, test: &Test, p: &mut FilterParams) -> String {
    match test {
        Test::Exists => format!("isNotNull({value})"),
        Test::Equals(want) => format!("({value} = {})", p.text(want)),
        Test::Contains(want) => format!("(positionCaseInsensitiveUTF8({value}, {}) > 0)", p.text(want)),
        Test::Like(pattern) => format!("(lowerUTF8({value}) LIKE {})", p.text(pattern)),
        Test::Order(cmp, want) => format!("({value} {} {})", cmp.as_sql(), p.text(want)),
        Test::Number(cmp, want) => format!(
            "(match({value}, '^-?[0-9]+(\\\\.[0-9]+)?([eE][-+]?[0-9]+)?$') AND toFloat64OrNull({value}) {} {})",
            cmp.as_sql(),
            p.push("Float64", want.to_string())
        ),
        Test::Time(cmp, at) => format!(
            "(match({value}, '^[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}([Tt ][0-9]{{2}}:[0-9]{{2}}.*)?$') \
             AND toUnixTimestamp64Milli(parseDateTime64BestEffortOrNull({value}, 3, 'UTC')) {} {})",
            cmp.as_sql(),
            p.int(*at)
        ),
    }
}
