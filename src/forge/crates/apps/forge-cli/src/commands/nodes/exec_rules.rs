//! `forge nodes exec-rules`: rules for commands and shells on nodes (D-336).

use clap::{ArgGroup, Args, Subcommand};
use forge_api_types::remote_rules::{ApprovalTimes, Hours, Matches, NewRule, Rule, TestRules, Tested};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::PlaceArgs;
use super::login_grants::listed;
use crate::api::Api;
use crate::commands::access::days;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::confirm;
use crate::support::input::file_body;
use crate::support::lookup::{enc, node_id};
use crate::{Global, connect, target};

const RULES: &str = "/api/v1/remote-access/rules";
const TIMES: &str = "/api/v1/remote-access/approval-times";

const RULE_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("ON", "/on"),
    ("RESULT", "/result"),
    ("MATCHES", "/matches"),
    ("WHERE", "/where"),
    ("FOR", "/for"),
    ("ACCOUNTS", "/accounts"),
    ("HOURS", "/hours"),
];

/// A rule as a table shows it.
#[derive(Debug, Serialize)]
struct Row {
    id: String,
    name: String,
    on: bool,
    result: String,
    matches: String,
    r#where: String,
    r#for: String,
    accounts: String,
    hours: String,
}

/// What a removal prints.
#[derive(Debug, Serialize)]
struct Removed {
    removed: String,
}

#[derive(Args, Debug)]
#[command(group = ArgGroup::new("matcher").required(true).multiple(false)
    .args(["programs", "exact", "any", "unknown", "shells", "containers"]))]
pub struct NewRuleArgs {
    /// What the rule is for; people see it when it stops them.
    name: String,
    /// `allow`, `reason`, `approve` or `block`. The strictest rule that matches counts.
    #[arg(long)]
    result: String,
    /// A program by name, such as `systemctl`; repeat it for more.
    #[arg(long = "program")]
    programs: Vec<String>,
    /// With `--program`: a regular expression for its arguments.
    #[arg(long, requires = "programs")]
    arguments: Option<String>,
    /// This command line and no other.
    #[arg(long)]
    exact: Option<String>,
    /// Every command and every shell.
    #[arg(long)]
    any: bool,
    /// Commands that no other rule names, or that cannot be understood.
    #[arg(long)]
    unknown: bool,
    /// Shells on a node.
    #[arg(long)]
    shells: bool,
    /// Shells and commands in containers.
    #[arg(long)]
    containers: bool,
    #[command(flatten)]
    place: PlaceArgs,
    /// Only on nodes of protected environments.
    #[arg(long)]
    protected: bool,
    /// Only for this person or service account; repeat it for more.
    #[arg(long = "user")]
    users: Vec<String>,
    /// Only for this access group; repeat it for more.
    #[arg(long = "group")]
    groups: Vec<String>,
    /// Only for this account on the node, also when `sudo` changes to it; repeat it for more.
    #[arg(long = "account", conflicts_with = "privileged_accounts")]
    accounts: Vec<String>,
    /// Only for `root` and accounts that are root in practice.
    #[arg(long)]
    privileged_accounts: bool,
    /// Only in these hours: `HH:MM-HH:MM`.
    #[arg(long, requires = "zone")]
    hours: Option<String>,
    /// The time zone of `--hours`, such as `Europe/Amsterdam`.
    #[arg(long, requires = "hours")]
    zone: Option<String>,
    /// The days of `--hours`, such as `mon-fri`; default every day.
    #[arg(long, requires = "hours")]
    days: Option<String>,
    /// With `--result approve`: how many people must approve (1 to 3, default 1).
    #[arg(long)]
    approvers: Option<u8>,
    /// With `--result approve`: only people of this access group can approve.
    #[arg(long)]
    approver_group: Option<String>,
    /// Keep the output of a command it matches, for `forge sessions replay`.
    #[arg(long)]
    keep_output: bool,
    /// Add it switched off.
    #[arg(long)]
    disabled: bool,
}

#[derive(Args, Debug)]
pub struct TestRuleArgs {
    /// The node.
    node: String,
    /// The account on the node.
    #[arg(long, short = 'l', default_value = "root")]
    login: String,
    /// For this person or service account; default: you.
    #[arg(long)]
    user: Option<String>,
    /// As if every rule was switched on.
    #[arg(long)]
    all_rules: bool,
    /// In a container instead of on the node.
    #[arg(long)]
    container: bool,
    /// The words are one shell command line, as with `forge nodes exec --shell`.
    #[arg(long)]
    shell: bool,
    /// The command; without one, a terminal is tested.
    #[arg(last = true)]
    argv: Vec<String>,
}

#[derive(Subcommand, Debug)]
pub enum ExecRulesCmd {
    /// List the rules.
    List,
    /// Add a rule (MFA).
    Add(Box<NewRuleArgs>),
    /// Add example rules, all switched off (MFA). Test them, then enable the ones you want.
    AddExamples,
    /// Replace a rule with the one in a JSON file (MFA).
    Update {
        /// The rule: id or name.
        rule: String,
        /// The body of `PUT /remote-access/rules/{id}`; `-` reads standard input.
        #[arg(long, short = 'f')]
        file: String,
    },
    /// Switch a rule on (MFA).
    Enable {
        /// The rule: id or name.
        rule: String,
    },
    /// Switch a rule off (MFA).
    Disable {
        /// The rule: id or name.
        rule: String,
    },
    /// Remove a rule (MFA).
    Remove {
        /// The rule: id or name.
        rule: String,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// What the rules say about a command or a terminal. Nothing runs.
    Test(TestRuleArgs),
    /// Show or change how long requests for an approval wait.
    Times {
        /// Minutes until a request nobody answered ends (1 to 1440; MFA).
        #[arg(long)]
        answer_minutes: Option<u32>,
        /// Minutes in which an approved request must be used (1 to 240; MFA).
        #[arg(long)]
        use_minutes: Option<u32>,
    },
}

fn matches(m: &Matches) -> String {
    match m {
        Matches::Any => "everything".to_owned(),
        Matches::Unknown => "commands no rule names".to_owned(),
        Matches::Program { names, arguments: None } => names.join(", "),
        Matches::Program { names, arguments: Some(a) } => format!("{} with /{a}/", names.join(", ")),
        Matches::Exact { command } => format!("exactly `{command}`"),
        Matches::Shell => "terminals".to_owned(),
        Matches::Container => "containers".to_owned(),
    }
}

impl From<&Rule> for Row {
    fn from(r: &Rule) -> Self {
        let result = match (r.result.as_str(), &r.approver_group) {
            ("approve", Some(g)) => format!("approve ({} of {})", r.approvers, g.name),
            ("approve", None) if r.approvers > 1 => format!("approve ({})", r.approvers),
            _ => r.result.clone(),
        };

        let place = format!("{} {}", r.scope.kind, r.scope.name);
        let who: Vec<String> = r.who.iter().map(|w| w.name.clone()).collect();

        Self {
            id: r.id.clone(),
            name: r.name.clone(),
            on: r.enabled,
            result,
            matches: matches(&r.matches),
            r#where: if r.protected_only { format!("{place}, protected only") } else { place },
            r#for: listed(&who, "everybody"),
            accounts: if r.privileged_accounts { "privileged".to_owned() } else { listed(&r.accounts, "any") },
            hours: r.hours.as_ref().map_or_else(
                || "always".to_owned(),
                |h| {
                    let days: Vec<&str> = h.days.iter().map(|d| d.as_str()).collect();
                    let on = if days.len() == 7 { String::new() } else { format!(" {}", days.join(",")) };

                    format!("{}-{}{on} ({})", h.start, h.end, h.zone)
                },
            ),
        }
    }
}

fn show_rules(g: &Global, answer: &Value, rules: &[Rule]) -> Result<()> {
    if g.output.is_machine() {
        out::result(g.output, answer, None);

        return Ok(());
    }

    let rows: Vec<Row> = rules.iter().map(Row::from).collect();
    out::result(g.output, &serde_json::to_value(rows)?, Some(RULE_COLS));

    Ok(())
}

fn hours(a: &NewRuleArgs) -> Result<Option<Hours>> {
    let (Some(hours), Some(zone)) = (&a.hours, &a.zone) else { return Ok(None) };

    let (start, end) =
        hours.split_once('-').ok_or_else(|| CliError::usage("--hours is written HH:MM-HH:MM, such as 18:00-08:00"))?;

    Ok(Some(Hours {
        days: a.days.as_deref().map(days).transpose()?.unwrap_or_else(Vec::new),
        start: start.trim().to_owned(),
        end: end.trim().to_owned(),
        zone: zone.clone(),
    }))
}

/// The body of `POST /api/v1/remote-access/rules`.
pub(super) fn rule_body(a: NewRuleArgs, scope: String) -> Result<Value> {
    let hours = hours(&a)?;

    let matches = match (a.exact, a.any, a.unknown, a.shells, a.containers) {
        (Some(command), ..) => Matches::Exact { command },
        (_, true, ..) => Matches::Any,
        (_, _, true, ..) => Matches::Unknown,
        (_, _, _, true, _) => Matches::Shell,
        (.., true) => Matches::Container,
        _ => Matches::Program { names: a.programs, arguments: a.arguments },
    };

    Ok(serde_json::to_value(NewRule {
        name: a.name,
        enabled: !a.disabled,
        scope: Some(scope),
        protected_only: a.protected,
        users: a.users,
        groups: a.groups,
        accounts: a.accounts,
        privileged_accounts: a.privileged_accounts,
        hours,
        matches,
        result: a.result,
        approvers: a.approvers,
        approver_group: a.approver_group,
        keep_output: a.keep_output,
    })?)
}

async fn find(api: &mut Api, needle: &str) -> Result<Rule> {
    let rules = Vec::<Rule>::deserialize(&api.get(RULES).await?)?;
    let found = rules.into_iter().find(|r| r.id == needle || r.name.eq_ignore_ascii_case(needle));

    found.ok_or_else(|| CliError::new(Exit::NotFound, format!("no rule `{needle}`; `forge nodes exec-rules list`")))
}

async fn save(g: &Global, api: &mut Api, id: &str, body: &Value) -> Result<()> {
    let v = api.put_json(&format!("{RULES}/{}", enc(id)), body).await?;

    show_rules(g, &v, &[Rule::deserialize(&v)?])
}

async fn switch(g: &Global, api: &mut Api, needle: &str, on: bool) -> Result<()> {
    let rule = find(api, needle).await?;
    let body = serde_json::to_value(NewRule { enabled: on, ..NewRule::from(&rule) })?;

    save(g, api, &rule.id, &body).await
}

async fn test(g: &Global, api: &mut Api, a: TestRuleArgs) -> Result<()> {
    let body = TestRules {
        server_id: node_id(api, &a.node).await?,
        account: a.login,
        user: a.user,
        shell: a.argv.is_empty(),
        command: (a.shell && !a.argv.is_empty()).then(|| a.argv.join(" ")),
        argv: (!a.shell && !a.argv.is_empty()).then_some(a.argv),
        container: a.container,
        all_rules: a.all_rules,
    };
    let v = api.post(&format!("{RULES}/test"), &serde_json::to_value(body)?).await?;

    if g.output.is_machine() {
        out::result(g.output, &v, None);

        return Ok(());
    }

    let t = Tested::deserialize(&v)?;

    crate::outln!(
        "{}",
        match t.result.as_str() {
            "block" => "Blocked.".to_owned(),
            "approve" if t.approvers > 1 => format!("Needs approvals by {} other people.", t.approvers),
            "approve" => "Needs an approval by somebody else.".to_owned(),
            "reason" => "Needs a reason.".to_owned(),
            _ => "Allowed.".to_owned(),
        }
    );

    for m in &t.matched {
        crate::outln!("  {}: \"{}\"", m.result, m.name);
    }

    if let Some(why) = &t.unknown {
        crate::outln!("The command is not fully understood: {why}.");
    }

    if !t.programs.is_empty() {
        crate::outln!("Programs found: {}", t.programs.join(", "));
    }

    Ok(())
}

async fn times(g: &Global, api: &mut Api, answer: Option<u32>, used: Option<u32>) -> Result<()> {
    let mut v = api.get(TIMES).await?;

    if answer.is_some() || used.is_some() {
        let now = ApprovalTimes::deserialize(&v)?;
        let new = ApprovalTimes {
            answer_minutes: answer.unwrap_or(now.answer_minutes),
            use_minutes: used.unwrap_or(now.use_minutes),
        };
        v = api.put_json(TIMES, &serde_json::to_value(new)?).await?;
    }

    out::result(g.output, &v, None);

    Ok(())
}

pub async fn exec_rules(g: &Global, cmd: ExecRulesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ExecRulesCmd::List => {
            let v = api.get(RULES).await?;
            show_rules(g, &v, &Vec::<Rule>::deserialize(&v)?)
        }
        ExecRulesCmd::Add(a) => {
            let scope = a.place.scope(&mut api).await?;
            let v = api.post(RULES, &rule_body(*a, scope)?).await?;
            show_rules(g, &v, &[Rule::deserialize(&v)?])
        }
        ExecRulesCmd::AddExamples => {
            let v = api.post(&format!("{RULES}/examples"), &Value::Null).await?;
            show_rules(g, &v, &Vec::<Rule>::deserialize(&v)?)
        }
        ExecRulesCmd::Update { rule, file } => {
            let rule = find(&mut api, &rule).await?;
            let path = "/api/v1/remote-access/rules/{id}";
            let file = if file == "-" { "@-".to_owned() } else { file };
            let body = file_body(&mut api, "PUT", path, &file).await?;
            save(g, &mut api, &rule.id, &body).await
        }
        ExecRulesCmd::Enable { rule } => switch(g, &mut api, &rule, true).await,
        ExecRulesCmd::Disable { rule } => switch(g, &mut api, &rule, false).await,
        ExecRulesCmd::Remove { rule, yes } => {
            let rule = find(&mut api, &rule).await?;
            confirm(g, yes, &format!("Remove the rule \"{}\"?", rule.name))?;
            api.call(reqwest::Method::DELETE, &format!("{RULES}/{}", enc(&rule.id)), None).await?;
            out::result(g.output, &serde_json::to_value(Removed { removed: rule.id })?, None);

            Ok(())
        }
        ExecRulesCmd::Test(a) => test(g, &mut api, a).await,
        ExecRulesCmd::Times { answer_minutes, use_minutes } => times(g, &mut api, answer_minutes, use_minutes).await,
    }
}
