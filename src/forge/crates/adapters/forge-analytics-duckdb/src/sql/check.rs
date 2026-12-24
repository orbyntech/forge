//! What a statement reads, from DuckDB's own syntax tree
//! (`json_serialize_sql` accepts nothing but `SELECT`).

use std::collections::HashSet;

use duckdb::Connection;
use serde_json::Value;

use super::{Table, sql_error, table_named};
use crate::Error;

/// Table functions that read no file, setting or other statement.
const FUNCTIONS: [&str; 3] = ["range", "generate_series", "unnest"];

/// The one statement of `sql` as a tree.
fn tree(c: &Connection, sql: &str) -> Result<Value, Error> {
    let json: String = c
        .query_row("SELECT json_serialize_sql(?::VARCHAR)::VARCHAR", [sql], |r| r.get(0))
        .map_err(|e| sql_error(&e))?;
    let mut v: Value = serde_json::from_str(&json)
        .map_err(|_| Error::Invalid("the query is nested too deeply to check; simplify it".into()))?;

    if v["error"] != Value::Bool(false) {
        let why = v["error_message"].as_str().unwrap_or("the statement could not be read");
        return Err(Error::Invalid(why.to_owned()));
    }

    match v["statements"].as_array_mut().map(std::mem::take).as_deref_mut() {
        Some([one]) => Ok(one["node"].take()),
        _ => Err(Error::Invalid("run one statement at a time".into())),
    }
}

/// Calls `f` with every object of the tree.
fn each<'a>(v: &'a Value, f: &mut impl FnMut(&'a Value) -> Result<(), Error>) -> Result<(), Error> {
    match v {
        Value::Object(o) => {
            f(v)?;
            o.values().try_for_each(|x| each(x, f))
        }
        Value::Array(a) => a.iter().try_for_each(|x| each(x, f)),
        _ => Ok(()),
    }
}

/// The unqualified name a table or function reference has, if it has one.
fn plain_name(path: &Value) -> Option<&str> {
    match path["path"].as_array().map(Vec::as_slice) {
        Some([one]) => one.as_str(),
        _ => None,
    }
}

/// The store's tables `sql` reads. Refuses every other source: files,
/// attached databases, system tables and other table functions.
pub fn tables_read(c: &Connection, sql: &str) -> Result<Vec<Table>, Error> {
    let node = tree(c, sql)?;
    let mut named = HashSet::new();

    // Names a `WITH` defines.
    each(&node, &mut |o| {
        let defs = o["cte_map"]["map"].as_array().into_iter().flatten();
        named.extend(defs.filter_map(|d| d["key"].as_str()).map(str::to_lowercase));

        Ok(())
    })?;

    let mut out: Vec<Table> = Vec::new();

    each(&node, &mut |o| {
        match o["type"].as_str() {
            Some("BASE_TABLE") => {
                let name = plain_name(&o["qualified_name"])
                    .ok_or_else(|| Error::Invalid("name a table without a database or schema".into()))?;

                if !named.contains(&name.to_lowercase()) {
                    let t = table_named(name)?;

                    if !out.contains(&t) {
                        out.push(t);
                    }
                }
            }
            Some("TABLE_FUNCTION") => {
                let name = plain_name(&o["function"]["qualified_name"]).unwrap_or("this function");

                if !FUNCTIONS.contains(&name) {
                    return Err(Error::Invalid(format!("`{name}` cannot be used as a table here")));
                }
            }
            Some("SHOW_REF") => {
                return Err(Error::Invalid("DESCRIBE and SHOW are not supported here".into()));
            }
            _ => {}
        }

        Ok(())
    })?;

    Ok(out)
}

/// Checks `SELECT count(*) FROM <table> WHERE (<condition>)`: one plain
/// `SELECT` without subqueries, so the condition means the same in the
/// `DELETE` of each file.
pub fn condition(c: &Connection, sql: &str) -> Result<(), Error> {
    let node = tree(c, sql)?;

    if node["type"] != "SELECT_NODE" {
        return Err(Error::Invalid("the condition must be one expression".into()));
    }

    each(&node["where_clause"], &mut |o| {
        if o["class"] == "SUBQUERY" {
            return Err(Error::Invalid(
                "a DELETE condition cannot hold a subquery; select the values first and list them".into(),
            ));
        }

        Ok(())
    })
}
