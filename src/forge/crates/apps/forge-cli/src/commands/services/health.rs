//! `forge services health` and `forge services set-health`.

use clap::Args;
use clap::builder::{PossibleValuesParser, TypedValueParser};
use forge_catalog::health::{Check, HealthPolicy, HttpProbe, Probe, Purpose, TcpProbe};
use serde::Serialize;
use serde_json::{Value, json};

use crate::Global;
use crate::api::{Api, now_ms};
use crate::error::{CliError, Result};
use crate::support::age::ago;
use crate::support::confirm;
use crate::support::lookup::add_node_names;
use crate::support::resolve::{read_text, resolve_app, show};

/// What `forge services set-health` changes.
#[derive(Args, Debug)]
pub struct SetHealthArgs {
    #[arg(id = "service", value_name = "SERVICE")]
    pub app: String,
    /// Replace the whole policy with this YAML or JSON file (`-` reads
    /// stdin): the `policy` of `forge -o json services health`.
    #[arg(long, short = 'f', value_name = "FILE", conflicts_with_all = ["http", "tcp", "remove", "clear", "default_checks"])]
    pub file: Option<String>,
    /// Add an HTTP check of this port and path (`8080/healthz`); any 2xx
    /// answer passes. A check of the same name and purpose is replaced.
    #[arg(long, value_name = "PORT[/PATH]", conflicts_with_all = ["tcp", "remove"])]
    pub http: Option<String>,
    /// Add a check that connects to this TCP port.
    #[arg(long, value_name = "PORT", conflicts_with = "remove")]
    pub tcp: Option<u16>,
    /// Remove the check with this name from the given purpose.
    #[arg(long, value_name = "NAME")]
    pub remove: Option<String>,
    /// What the check is for: startup, readiness or liveness.
    #[arg(long = "for", value_name = "PURPOSE", default_value = "readiness", value_parser = purposes())]
    pub purpose: Purpose,
    /// The new check's name (default: `http` or `tcp`).
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
    /// Turn Forge's own checks (unit active, container running) on or off.
    #[arg(long, value_name = "on|off", value_parser = on_off())]
    pub default_checks: Option<bool>,
    /// Remove every configured check first; Forge's default checks stay.
    #[arg(long)]
    pub clear: bool,
    #[arg(long)]
    pub environment: Option<String>,
    #[arg(long)]
    pub yes: bool,
}

/// The names of [`Purpose`]; clap lists them in the help and in the error.
fn purposes() -> impl TypedValueParser<Value = Purpose> {
    PossibleValuesParser::new(["startup", "readiness", "liveness"]).map(|s| match s.as_str() {
        "startup" => Purpose::Startup,
        "liveness" => Purpose::Liveness,
        _ => Purpose::Readiness,
    })
}

fn on_off() -> impl TypedValueParser<Value = bool> {
    PossibleValuesParser::new(["on", "off"]).map(|s| s == "on")
}

/// The body of `PUT /services/{id}/health`.
#[derive(Serialize)]
struct PolicyBody<'a> {
    policy: &'a HealthPolicy,
    expected_updated_at: Option<i64>,
}

/// `8080`, `8080/healthz` or `:8080/healthz` as port and path.
fn port_and_path(s: &str) -> Result<(u16, String)> {
    let s = s.strip_prefix(':').unwrap_or(s);
    let (port, path) = s.split_once('/').map_or((s, String::new()), |(p, rest)| (p, rest.to_owned()));
    let port = port.parse().map_err(|_| CliError::usage("--http: a port and a path, such as `8080/healthz`"))?;

    Ok((port, format!("/{path}")))
}

fn section(p: &mut HealthPolicy, purpose: Purpose) -> &mut Vec<Check> {
    match purpose {
        Purpose::Startup => &mut p.startup,
        Purpose::Readiness => &mut p.readiness,
        Purpose::Liveness => &mut p.liveness,
    }
}

/// The check the flags describe; limits and thresholds are the policy's
/// defaults.
fn new_check(a: &SetHealthArgs) -> Result<Option<Check>> {
    let (kind, probe) = match (&a.http, a.tcp) {
        (Some(target), _) => {
            let (port, path) = port_and_path(target)?;
            ("http", Probe::Http(HttpProbe::get(port, path)))
        }
        (None, Some(port)) => ("tcp", Probe::Tcp(TcpProbe::new(port))),
        (None, None) => return Ok(None),
    };

    Ok(Some(Check::new(a.name.as_deref().unwrap_or(kind), probe)))
}

/// `policy` with the changes the flags ask for.
pub(crate) fn changed(mut policy: HealthPolicy, a: &SetHealthArgs) -> Result<HealthPolicy> {
    let check = new_check(a)?;

    if check.is_none() && a.remove.is_none() && a.default_checks.is_none() && !a.clear {
        return Err(CliError::usage(
            "nothing to change: give --file, --http, --tcp, --remove, --default-checks or --clear",
        ));
    }

    if a.clear {
        policy = HealthPolicy::default();
    }

    if let Some(on) = a.default_checks {
        policy.default_checks = on;
    }

    let checks = section(&mut policy, a.purpose);

    if let Some(name) = &a.remove {
        let before = checks.len();
        checks.retain(|c| c.name != *name);

        if checks.len() == before {
            return Err(CliError::usage(format!("there is no {} check named `{name}`", a.purpose.as_str())));
        }
    }

    if let Some(check) = check {
        match checks.iter_mut().find(|c| c.name == check.name) {
            Some(old) => *old = check,
            None => checks.push(check),
        }
    }

    Ok(policy)
}

/// The policy in a YAML or JSON file, alone or under `policy` (as `forge -o
/// json services health` prints it).
pub(crate) fn policy_in(text: &str) -> Result<HealthPolicy> {
    let mut doc = forge_catalog::yaml::parse_document(text).map_err(|e| CliError::usage(e.to_string()))?;

    for key in ["result", "policy"] {
        if let Some(inner) = doc.get_mut(key) {
            doc = inner.take();
        }
    }

    serde_json::from_value(doc).map_err(|e| CliError::usage(format!("not a valid health policy: {e}")))
}

/// Changes the policy and prints the checks that now apply. The version it
/// read goes along, so an edit made meanwhile is not overwritten.
pub(crate) async fn set_health(g: &Global, api: &mut Api, a: &SetHealthArgs) -> Result<()> {
    let app = resolve_app(api, &a.app, a.environment.as_deref()).await?;
    let path = health_path(&app);
    let stored = api.get(&path).await?;

    let policy = match &a.file {
        Some(f) => policy_in(&read_text(f)?)?,
        None => {
            let now = serde_json::from_value(stored["policy"].clone())
                .map_err(|e| CliError::usage(format!("this forge does not know the stored policy: {e}")))?;
            changed(now, a)?
        }
    };

    if let Some(e) = policy.validate().first() {
        return Err(CliError::usage(format!("{}: {}", e.field, e.message)));
    }

    let n = policy.checks().count();
    confirm(g, a.yes, &format!("Save {n} configured check(s) for {} and run them on its nodes?", a.app))?;
    let body = PolicyBody { policy: &policy, expected_updated_at: stored["updated_at"].as_i64() };
    let body = serde_json::to_value(body).map_err(|e| CliError::usage(e.to_string()))?;
    let saved = api.call(reqwest::Method::PUT, &path, Some(&body)).await?;

    print_checks(g, api, &saved).await
}

/// The service's checks with their latest result, one line per check and node.
pub(crate) async fn health(g: &Global, api: &mut Api, app: &str, environment: Option<&str>) -> Result<()> {
    let app = resolve_app(api, app, environment).await?;
    let v = api.get(&health_path(&app)).await?;

    print_checks(g, api, &v).await
}

fn health_path(app: &Value) -> String {
    format!("/api/v1/services/{}/health", app["id"].as_str().unwrap_or_default())
}

/// What Forge warns about, one line each.
fn warnings(v: &Value) -> Vec<String> {
    let list = v["warnings"].as_array().into_iter().flatten();

    list.filter_map(|w| w["message"].as_str()).map(|m| format!("warning: {m}")).collect()
}

/// `passing (40 s ago)`, or that nothing was heard.
fn last_result(check: Option<&Value>, now: i64) -> String {
    let Some(at) = check.and_then(|c| c["received_at"].as_i64()) else { return "no data yet".to_owned() };
    let state = check.and_then(|c| c["state"].as_str()).unwrap_or("unknown");

    format!("{state} ({})", ago(at, now))
}

/// One row per check and node; a service without nodes has one row per check.
fn check_rows(v: &Value, now: i64) -> Vec<Value> {
    let nodes: Vec<&Value> = v["instances"].as_array().into_iter().flatten().collect();
    let mut rows = Vec::new();

    for s in v["summaries"].as_array().into_iter().flatten() {
        let on = s["enabled"] == true;
        let row = |server: &Value, result: String| {
            json!({
                "purpose": s["purpose"],
                "name": s["name"],
                "enabled": if on { "yes" } else { "no" },
                "server_id": server,
                "result": if on { result } else { "-".to_owned() },
                "summary": s["summary"],
            })
        };

        if nodes.is_empty() {
            rows.push(row(&Value::Null, "not on a node".to_owned()));
        }

        for n in &nodes {
            let same = |c: &&Value| c["purpose"] == s["purpose"] && c["name"] == s["name"];
            let check = n["checks"].as_array().into_iter().flatten().find(same);
            rows.push(row(&n["server_id"], last_result(check, now)));
        }
    }

    rows
}

async fn print_checks(g: &Global, api: &mut Api, v: &Value) -> Result<()> {
    if g.output.is_machine() {
        return show(g, v, None);
    }

    for warning in warnings(v) {
        crate::errln!("{warning}");
    }

    let mut rows = check_rows(v, now_ms());
    add_node_names(api, &mut rows, "server_id").await;

    show(
        g,
        &Value::Array(rows),
        Some(&[
            ("PURPOSE", "/purpose"),
            ("NAME", "/name"),
            ("ENABLED", "/enabled"),
            ("NODE", "/node"),
            ("LAST RESULT", "/result"),
            ("SUMMARY", "/summary"),
        ]),
    )
}

#[cfg(test)]
mod tests {
    use clap::Parser as _;

    use super::*;
    use crate::commands::services::ServicesCmd;

    fn args(more: &[&str]) -> SetHealthArgs {
        let all = ["forge", "services", "set-health", "api"].iter().chain(more);

        match crate::Cli::try_parse_from(all).map(|c| c.cmd) {
            Ok(crate::Cmd::Services(c)) => match *c {
                ServicesCmd::SetHealth(a) => *a,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn flags_add_replace_and_remove_one_check() {
        let p = changed(HealthPolicy::default(), &args(&["--http", "8080/healthz"])).unwrap();
        assert_eq!(p.readiness.len(), 1);
        assert!(p.default_checks && p.validate().is_empty());

        let p = changed(p, &args(&["--tcp", "5432", "--for", "liveness", "--name", "db"])).unwrap();
        let p = changed(p, &args(&["--http", ":9090/ready?x=1"])).unwrap();
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!((v["readiness"][0]["probe"]["port"].as_u64(), p.readiness.len()), (Some(9090), 1), "{v}");
        assert_eq!(v["readiness"][0]["probe"]["path"], "/ready?x=1");
        assert_eq!(v["liveness"][0]["name"], "db");

        assert!(changed(p.clone(), &args(&["--remove", "db"])).is_err(), "it is a liveness check");
        let p = changed(p, &args(&["--remove", "db", "--for", "liveness"])).unwrap();
        assert!(p.liveness.is_empty());
        let p = changed(p, &args(&["--clear", "--default-checks", "off"])).unwrap();
        assert!(p.checks().next().is_none() && !p.default_checks);
        assert!(changed(p, &args(&[])).is_err(), "nothing to change");
    }

    #[test]
    fn every_check_shows_its_last_result_and_age_per_node() {
        let check = |at: Value, state: &str| json!({ "purpose": "liveness", "name": "default", "state": state, "received_at": at });
        let v = json!({
            "summaries": [
                { "purpose": "liveness", "name": "default", "enabled": true },
                { "purpose": "readiness", "name": "http", "enabled": false },
            ],
            "instances": [
                { "server_id": "a", "checks": [check(json!(0), "passing")] },
                { "server_id": "b", "checks": [check(Value::Null, "unknown")] },
            ],
        });
        let rows = check_rows(&v, 40_000);
        let results: Vec<_> = rows.iter().map(|r| r["result"].as_str().unwrap()).collect();
        assert_eq!(results, ["passing (40 s ago)", "no data yet", "-", "-"]);

        let unplaced = json!({ "summaries": v["summaries"], "instances": [] });
        assert_eq!(check_rows(&unplaced, 0)[0]["result"], "not on a node");
    }

    #[test]
    fn warnings_are_printed_one_a_line() {
        let v = json!({ "warnings": [{ "code": "unpublished_port", "message": "port 80 is not published" }] });
        assert_eq!(warnings(&v), ["warning: port 80 is not published"]);
        assert!(warnings(&json!({})).is_empty(), "an older server");
    }

    #[test]
    fn a_file_is_yaml_or_the_json_the_cli_prints() {
        let yaml = "liveness:\n  - name: live\n    probe: { type: tcp, port: 80 }\n";
        let p = policy_in(yaml).unwrap();
        assert_eq!(p.liveness[0].name, "live");
        let printed = json!({ "ok": true, "result": { "policy": p, "updated_at": 1 } }).to_string();
        assert_eq!(policy_in(&printed).unwrap(), p);
        assert!(policy_in("livenes: []").is_err(), "an unknown field is refused");
    }
}
