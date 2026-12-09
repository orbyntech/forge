//! The XML document writer.

use std::fmt::Write as _;

use serde_json::Value;

use super::SCHEMA;

pub(super) fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());

    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\r' | '\t') => {}
            c => o.push(c),
        }
    }

    o
}

pub(super) fn xml_name_ok(k: &str) -> bool {
    let mut cs = k.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !k.to_ascii_lowercase().starts_with("xml")
}

pub(super) fn xml(name: &str, v: &Value, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);

    let (open, close) = if xml_name_ok(name) {
        (name.to_owned(), name.to_owned())
    } else {
        (format!("entry key=\"{}\"", xml_escape(name)), "entry".to_owned())
    };

    match v {
        Value::Null => {
            let _ = writeln!(out, "{pad}<{open} nil=\"true\"/>");
        }
        Value::Object(m) => {
            let _ = writeln!(out, "{pad}<{open}>");

            for (k, x) in m {
                xml(k, x, indent + 1, out);
            }

            let _ = writeln!(out, "{pad}</{close}>");
        }
        Value::Array(a) => {
            let _ = writeln!(out, "{pad}<{open}>");

            for x in a {
                xml("item", x, indent + 1, out);
            }

            let _ = writeln!(out, "{pad}</{close}>");
        }
        Value::String(s) => {
            let _ = writeln!(out, "{pad}<{open}>{}</{close}>", xml_escape(s));
        }
        other => {
            let _ = writeln!(out, "{pad}<{open}>{other}</{close}>");
        }
    }
}

/// The envelope as an XML document: `<forge schema="…"><result>…</result></forge>`.
#[must_use]
pub fn to_xml(envelope: &Value) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(out, "<forge schema=\"{SCHEMA}\">");

    for (k, x) in envelope.as_object().into_iter().flatten().filter(|(k, _)| *k != "schema") {
        xml(k, x, 1, &mut out);
    }

    out.push_str("</forge>\n");

    out
}
