use super::*;
use serde_json::{Value, json};

#[test]
fn tables_align_and_clip() {
    let rows = vec![json!({"id": "a1", "name": "lab-b", "n": 3}), json!({"id": "b22", "name": null})];
    let t = table(&rows, &[("ID", "/id"), ("NAME", "/name"), ("N", "/n")]);
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines[0], "ID   NAME   N");
    assert_eq!(lines[1], "a1   lab-b  3");
    assert_eq!(lines[2], "b22  -      -");
    assert_eq!(clip("abcdef", 4), "abc…");
}

#[test]
fn single_object_with_columns_is_a_one_row_table() {
    let v = json!({"suffix": "local", "source": "default"});
    let t = table(std::slice::from_ref(&v), &[("SUFFIX", "/suffix"), ("SOURCE", "/source")]);
    assert_eq!(t, "SUFFIX  SOURCE\nlocal   default\n");
}

#[test]
fn status_columns_are_coloured_only_when_asked() {
    let rows = vec![json!({"name": "failed", "status": "online"})];
    let cols: &[Col] = &[("NAME", "/name"), ("STATUS", "/status")];
    let plain = table_styled(&rows, cols, false, None);
    assert!(!plain.contains('\x1b'));
    let c = table_styled(&rows, cols, true, None);
    assert!(c.contains(&format!("{GREEN}online{RESET}")));

    // A name that happens to be a status word stays plain.
    assert!(c.contains("failed  "));
    assert!(!c.contains(&format!("{RED}failed")));
}

#[test]
fn objects_render_as_key_value_with_sections_and_dates() {
    let v = json!({
        "hostname": "lab-a",
        "status": "online",
        "last_seen_at": 1_700_000_000_000_i64,
        "facts": {"cpus": 2, "os": "debian"},
        "tags": ["a", "b"],
        "empty": "",
        "instances": [{"node": "lab-b", "status": "deployed"}],
    });
    let t = human_with(&v, false, None);
    assert!(t.contains("hostname      lab-a"), "{t}");
    assert!(t.contains("last_seen_at  2023-11-14 22:13:20 UTC"), "{t}");
    assert!(t.contains("facts:\n  cpus  2\n  os    debian"), "{t}");
    assert!(t.contains("tags          a, b"), "{t}");
    assert!(!t.contains("empty"), "empty fields are hidden: {t}");
    assert!(t.contains("instances:\n  NODE   STATUS\n  lab-b  deployed"), "{t}");
    assert!(!t.contains('{'), "no raw JSON: {t}");
}

#[test]
fn yaml_and_xml_documents() {
    // Keys in sorted order: serde_json's `preserve_order` feature is on when
    // the workspace builds together and off for this crate alone, so the
    // expected text must hold either way.
    let v =
        json!({"result": {"e": [], "list": [{"x": "1"}, "y"], "n": 1, "name": "a: b", "ok": true}, "schema": SCHEMA});
    let y = to_yaml(&v);
    assert_eq!(
        y,
        "---\nresult:\n  e: []\n  list:\n    - x: \"1\"\n    - y\n  n: 1\n  name: \"a: b\"\n  ok: true\nschema: forge.cli/v1\n"
    );
    let x = to_xml(&v);
    assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<forge schema=\"forge.cli/v1\">\n"));
    assert!(x.contains("    <name>a: b</name>\n"), "{x}");
    assert!(x.contains("      <item>\n        <x>1</x>\n      </item>\n      <item>y</item>\n"), "{x}");
    assert!(!x.contains("<schema>"));
    assert_eq!(xml_escape("<a&'\">"), "&lt;a&amp;&apos;&quot;&gt;");
    let mut o = String::new();
    xml("1bad key", &json!(null), 0, &mut o);
    assert_eq!(o, "<entry key=\"1bad key\" nil=\"true\"/>\n");
}

#[test]
fn pages_cut_rows_and_say_what_is_next() {
    let rows: Vec<Value> = (1..=120).map(|i| json!({ "n": i })).collect();
    let p = Page { limit: Some(50), page: 1 };
    let mut r = rows.clone();
    assert_eq!(p.cut(&mut r, Total::Rows).as_deref(), Some("showing 1–50 of 120 · next: --page 2 · every row: --all"));
    assert_eq!(r.len(), 50);
    let mut r = rows.clone();
    let f = Page { limit: Some(50), page: 3 }.cut(&mut r, Total::Rows);
    assert_eq!(f.as_deref(), Some("showing 101–120 of 120 · every row: --all"));
    assert_eq!(r[0]["n"], 101);
    let mut r = rows.clone();
    assert_eq!(Page { limit: None, page: 1 }.cut(&mut r, Total::Rows).as_deref(), Some("120 rows"));
    assert_eq!(r.len(), 120);
    let mut r: Vec<Value> = rows[..100].to_vec();
    let f = Page { limit: Some(50), page: 2 }.cut(&mut r, Total::AtLeast);
    assert_eq!(f.as_deref(), Some("showing 51–100 of 100+ · next: --page 3 · every row: --all"));
    let mut r: Vec<Value> = rows[..50].to_vec();
    let f = Page { limit: Some(50), page: 1 }.cut(&mut r, Total::Known(312));
    assert_eq!(f.as_deref(), Some("showing 1–50 of 312 · next: --page 2 · every row: --all"));
    assert_eq!(Page { limit: Some(50), page: 2 }.fetch(), Some(100));
}

#[test]
fn epoch_ms_only_in_range() {
    assert_eq!(datetime(0, None), None);
    assert_eq!(datetime(1_700_000_000_000, None).as_deref(), Some("2023-11-14 22:13:20 UTC"));
    let cet = time::UtcOffset::from_hms(1, 0, 0).ok();
    assert_eq!(datetime(1_700_000_000_000, cet).as_deref(), Some("2023-11-14 23:13:20 +01:00"));
    assert_eq!(scalar("count", &json!(1_700_000_000_000_i64), None), "1700000000000");
}
