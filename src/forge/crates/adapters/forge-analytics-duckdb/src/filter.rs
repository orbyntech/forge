//! SQL of a parsed log search (D-345). It follows
//! [`LogExpr::matches`](forge_core::log_filter::LogExpr::matches): every
//! condition is true or false, never NULL. Text from the search is always a
//! bound parameter.

use forge_core::log_filter::{LogExpr, Operand, PropertyName, Test, TextColumn, TimeColumn};

use crate::params::Params;

/// The condition for `e`, in brackets where it needs them.
pub(crate) fn condition(e: &LogExpr, p: &mut Params) -> String {
    match e {
        LogExpr::All(parts) => joined(parts, " AND ", "TRUE", p),
        LogExpr::Any(parts) => joined(parts, " OR ", "FALSE", p),
        LogExpr::Not(inner) => format!("(NOT {})", condition(inner, p)),
        LogExpr::Text(text) => {
            let t = p.text(text.as_str());
            format!("(contains(lower(message), {t}) OR contains(lower(exception), {t}))")
        }
        LogExpr::Value(operand, test) => {
            let value = operand_sql(operand, p);
            format!("coalesce({}, FALSE)", test_sql(&value, test, p))
        }
        LogExpr::Time(column, cmp, at) => {
            let column = match column {
                TimeColumn::Event => "ts",
                TimeColumn::Ingested => "ingest_ts",
            };

            format!("({column} {} {})", cmp.as_sql(), p.int(*at))
        }
        LogExpr::Levels(levels) => p.in_list("level", levels.iter().map(|l| l.as_str().to_owned())),
        LogExpr::EventType(t) => format!("(event_type = {})", p.int(i64::from(*t))),
        LogExpr::Services(ids) => known(&p.in_list("service_id", ids.iter().map(ToString::to_string))),
        LogExpr::Nodes(ids) => known(&p.in_list("server_id", ids.iter().map(ToString::to_string))),
        // The server replaces names before it asks.
        LogExpr::Place(..) => "FALSE".into(),
    }
}

/// A list test on a column that can be NULL.
fn known(test: &str) -> String {
    format!("coalesce({test}, FALSE)")
}

fn joined(parts: &[LogExpr], with: &str, empty: &str, p: &mut Params) -> String {
    let list: Vec<String> = parts.iter().map(|e| condition(e, p)).collect();
    if list.is_empty() { empty.into() } else { format!("({})", list.join(with)) }
}

/// The operand as text; NULL when it is missing.
pub(crate) fn operand_sql(operand: &Operand, p: &mut Params) -> String {
    let column = match operand {
        Operand::Property(name) => return property_sql(name, p),
        Operand::Column(TextColumn::Properties) => return "nullif(properties, '{}')".into(),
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

    format!("nullif({column}, '')")
}

fn property_sql(name: &PropertyName, p: &mut Params) -> String {
    let whole = p.text(json_path(std::slice::from_ref(&name.name)));

    if name.path.is_empty() {
        return format!("json_extract_string(properties, {whole})");
    }

    let nested = p.text(json_path(&name.path));

    format!("coalesce(json_extract_string(properties, {whole}), json_extract_string(properties, {nested}))")
}

/// A JSON path that names each key exactly.
fn json_path(steps: &[String]) -> String {
    steps.iter().fold("$".to_owned(), |path, step| format!("{path}.{}", serde_json::Value::String(step.clone())))
}

fn test_sql(value: &str, test: &Test, p: &mut Params) -> String {
    match test {
        Test::Exists => format!("({value} IS NOT NULL)"),
        Test::Equals(want) => format!("({value} = {})", p.text(want.as_str())),
        Test::Contains(want) => format!("contains(lower({value}), {})", p.text(want.as_str())),
        Test::Like(pattern) => format!("(lower({value}) LIKE {} ESCAPE '\\')", p.text(pattern.as_str())),
        Test::Order(cmp, want) => format!("({value} {} {})", cmp.as_sql(), p.text(want.as_str())),
        Test::Number(cmp, want) => format!(
            "(regexp_full_match({value}, '-?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?') \
             AND TRY_CAST({value} AS DOUBLE) {} {})",
            cmp.as_sql(),
            p.double(*want)
        ),
        Test::Time(cmp, at) => format!(
            "(regexp_full_match({value}, '[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}([Tt ][0-9]{{2}}:[0-9]{{2}}.*)?') \
             AND epoch_ms(TRY_CAST({value} AS TIMESTAMPTZ)) {} {})",
            cmp.as_sql(),
            p.int(*at)
        ),
    }
}
