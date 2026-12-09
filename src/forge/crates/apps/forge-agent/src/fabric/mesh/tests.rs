use super::*;
use crate::error::seen;

/// The kinds of a failed mesh command, as the helper reports them.
#[tokio::test]
async fn command_failure_kinds_are_pinned() {
    let e = run("sh", &["-c", "echo out; echo err >&2; exit 1"]).await.unwrap_err();
    let text = "sh -c echo out; echo err >&2; exit 1: out\nerr".to_owned();
    assert_eq!(seen(e), ("Tool", text));

    let e = run_stdin("sh", &["-c", "cat >/dev/null; echo ' no ' >&2; exit 1"], "input").await.unwrap_err();
    assert_eq!(seen(e), ("Tool", "sh: no".to_owned()));

    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("no-such-program").display().to_string();
    let gone = std::io::Error::from_raw_os_error(2);
    assert_eq!(seen(run(&missing, &[]).await.unwrap_err()), ("IoAt", format!("{missing}: {gone}")));
    assert_eq!(seen(run_stdin(&missing, &[], "").await.unwrap_err()), ("IoAt", format!("{missing}: {gone}")));
}

/// An operation the catalog refuses reaches the helper's answer with the
/// catalog's text and no refusal code.
#[tokio::test]
async fn invalid_operations_are_pinned() {
    let op = FabricOp::Key { iface: "Bad Iface".into() };
    let why = op.validate().unwrap_err();
    let e = run_op(&op).await.unwrap_err();

    assert_eq!((e.code, e.message), (None, why));
}
