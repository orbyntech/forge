use clap::Parser;
use reqwest::header::{HeaderMap, HeaderValue, SET_COOKIE};
use serde_json::json;

use super::*;
use crate::commands::auth::AuthCmd;
use crate::{Cli, Cmd};

fn read(input: &str, totp_stdin: bool, totp_arg: Option<&str>) -> Result<(Secret, Option<Secret>)> {
    read_secrets(&mut input.as_bytes(), totp_stdin, totp_arg.map(str::to_owned))
}

/// The password is the first line, without its line ending; spaces inside
/// it are kept.
#[test]
fn the_password_is_the_first_line_of_stdin() {
    let (pw, totp) = read("pa ss word \r\nignored\n", false, None).unwrap();
    assert_eq!(pw.expose(), "pa ss word ");
    assert!(totp.is_none());

    let (pw, _) = read("no-newline", false, None).unwrap();
    assert_eq!(pw.expose(), "no-newline");

    for empty in ["", "\n", "\r\n"] {
        let e = read(empty, false, None).unwrap_err();
        assert_eq!(e.exit, Exit::Usage, "{empty:?}");
    }
}

/// `--totp-stdin` takes the second line; `--totp` the argument; either must
/// be 6 digits.
#[test]
fn the_one_time_code_comes_from_the_second_line_or_the_flag() {
    let (_, totp) = read("pw\n123456\n", true, None).unwrap();
    assert_eq!(totp.as_ref().map(Secret::expose), Some("123456"));

    let (_, totp) = read("pw\n", false, Some(" 654321 ")).unwrap();
    assert_eq!(totp.as_ref().map(Secret::expose), Some("654321"));

    assert_eq!(read("pw\n", true, None).unwrap_err().exit, Exit::Usage, "no second line");
    assert_eq!(read("pw\n12345\n", true, None).unwrap_err().exit, Exit::Usage, "five digits");
    assert_eq!(read("pw\n", false, Some("12a456")).unwrap_err().exit, Exit::Usage, "not digits");
}

/// Secrets never show in debug output.
#[test]
fn secrets_are_redacted_in_debug_output() {
    let c = Credentials { username: "admin".into(), password: Secret("hunter2".into()), totp: None };
    let shown = format!("{c:?}");

    assert!(!shown.contains("hunter2") && shown.contains("admin"), "{shown}");
}

/// The challenge is parsed as the server sends it, solved, and the nonce
/// passes the server's own check.
#[tokio::test]
async fn the_login_challenge_is_parsed_and_solved() {
    let v = json!({
        "required": true,
        "id": "c1",
        "algorithm": "sha256-leading-zero-bits",
        "salt": "00112233445566778899aabbccddeeff",
        "difficulty": 12,
        "expires_at": 0,
    });
    let c = parse_challenge(&v).unwrap().unwrap();
    assert_eq!((c.id.as_str(), c.bits, c.salt.len()), ("c1", 12, 16));

    let nonce = solve(&c).await.unwrap();
    assert!(forge_secrets::pow::check(&c.salt, &nonce, c.bits), "nonce {nonce}");
    assert!(!forge_secrets::pow::check(&c.salt, &nonce, 40), "not trivially valid");
}

/// No challenge when the server asks for none; anything the CLI cannot
/// solve is refused before any work.
#[test]
fn challenges_the_cli_cannot_solve_are_refused() {
    assert_eq!(parse_challenge(&json!({ "required": false })).unwrap(), None);

    let base = json!({ "required": true, "id": "c", "algorithm": "sha256-leading-zero-bits", "salt": "abcd", "difficulty": 4 });
    let with = |k: &str, v: Value| {
        let mut x = base.clone();
        x[k] = v;
        x
    };

    assert!(parse_challenge(&base).unwrap().is_some());
    assert!(parse_challenge(&with("algorithm", json!("md5"))).is_err());
    assert!(parse_challenge(&with("salt", json!("xyz"))).is_err());
    assert!(parse_challenge(&with("difficulty", json!(64))).is_err(), "harder than the server ever asks");
    assert!(parse_challenge(&with("id", Value::Null)).is_err());
}

/// The session cookie is found among several `Set-Cookie` headers.
#[test]
fn the_session_cookie_is_read_from_set_cookie() {
    let mut h = HeaderMap::new();
    h.append(SET_COOKIE, HeaderValue::from_static("forge_csrf=c1; Path=/; SameSite=Strict"));
    h.append(SET_COOKIE, HeaderValue::from_static("forge_session=s3cr3t; Path=/; HttpOnly; SameSite=Strict"));

    assert_eq!(set_cookie(&h, "forge_session").as_deref(), Some("s3cr3t"));
    assert_eq!(set_cookie(&h, "forge_csrf").as_deref(), Some("c1"));
    assert_eq!(set_cookie(&h, "other"), None);
}

/// The code is taken from the redirect only with our state.
#[test]
fn the_code_needs_our_state() {
    let loc = "http://127.0.0.1/callback?code=abc&state=xyz";

    assert_eq!(code_from_redirect(loc, "xyz").as_deref(), Some("abc"));
    assert_eq!(code_from_redirect(loc, "other"), None);
    assert_eq!(code_from_redirect("http://127.0.0.1/callback?state=xyz", "xyz"), None);
    assert_eq!(code_from_redirect("/login?next=x", "xyz"), None, "sent to the login page");
}

/// `--username`, `--password-stdin`, `--totp`, `--totp-stdin`, `--device`.
type LoginFlags = (Option<String>, bool, Option<String>, bool, bool);

/// The `auth login` flags of a command line, or `None` when it is refused.
fn login_flags(args: &[&str]) -> Option<LoginFlags> {
    let all = ["forge", "auth", "login"].iter().chain(args).copied();

    match Cli::try_parse_from(all).ok()?.cmd {
        Cmd::Auth(AuthCmd::Login { username, password_stdin, totp, totp_stdin, device, .. }) => {
            Some((username, password_stdin, totp, totp_stdin, device))
        }
        _ => None,
    }
}

/// `--username` and `--password-stdin` go together; the code flags need
/// them and exclude each other; `--device` is a different sign-in.
#[test]
fn password_login_flags_are_checked() {
    let ok = login_flags(&["--username", "admin", "--password-stdin"]).unwrap();
    assert_eq!(ok, (Some("admin".into()), true, None, false, false));

    let with_code = login_flags(&["--username", "admin", "--password-stdin", "--totp", "123456"]).unwrap();
    assert_eq!(with_code.2.as_deref(), Some("123456"));
    assert!(login_flags(&["--username", "admin", "--password-stdin", "--totp-stdin"]).is_some_and(|f| f.3));
    assert!(login_flags(&[]).is_some(), "browser sign-in stays the default");

    for refused in [
        &["--username", "admin"][..],
        &["--password-stdin"],
        &["--totp", "123456"],
        &["--totp-stdin"],
        &["--username", "admin", "--password-stdin", "--totp", "123456", "--totp-stdin"],
        &["--username", "admin", "--password-stdin", "--device"],
        &["--password", "hunter2"],
    ] {
        assert!(login_flags(refused).is_none(), "{refused:?}");
    }
}
