//! `forge nodes login-grants` and `forge nodes access`: who may use which
//! account on which node (D-333).

use clap::{Args, Subcommand};
use forge_api_types::remote_access::{AccessReport, LoginGrant, NewLoginGrant, NodeAccess, SetLoginPolicy};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::Api;
use crate::commands::tunnel::parse_lifetime;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::confirm;
use crate::support::lookup::{cluster_id, enc, id_of, node_id, resolve};
use crate::{Global, connect, target};

const GRANTS: &str = "/api/v1/remote-access/login-grants";
const POLICY: &str = "/api/v1/remote-access/login-policy";

const GRANT_COLS: &[Col] = &[
    ("ID", "/id"),
    ("FOR", "/for"),
    ("WHERE", "/where"),
    ("ACCOUNTS", "/accounts"),
    ("DEFAULT", "/default"),
    ("COMMANDS", "/commands"),
    ("SSH TUNNEL", "/ssh_tunnel"),
    ("EXPIRES", "/expires"),
];

const FINDING_COLS: &[Col] = &[
    ("PERSON", "/user/name"),
    ("NODE", "/node/name"),
    ("ACCOUNT", "/account"),
    ("WHY", "/reason"),
    ("TIMES", "/count"),
    ("LAST", "/last_at"),
];

const ACCESS_COLS: &[Col] = &[
    ("NODE", "/where"),
    ("ACCOUNTS", "/accounts"),
    ("DEFAULT", "/default"),
    ("COMMANDS", "/commands"),
    ("SHELL", "/shell"),
    ("SSH TUNNEL", "/ssh_tunnel"),
    ("WHEN", "/when"),
];

/// A grant, or what the grants give on one node, as a table shows it.
#[derive(Debug, Default, Serialize)]
struct Row {
    id: String,
    r#for: String,
    r#where: String,
    accounts: String,
    default: Option<String>,
    commands: String,
    shell: bool,
    ssh_tunnel: bool,
    expires: String,
    /// When the access holds.
    when: String,
}

/// What a removal prints.
#[derive(Debug, Serialize)]
struct Removed {
    removed: String,
}

#[derive(Args, Debug)]
pub struct NewGrantArgs {
    /// The person or service account: user name, e-mail or id.
    #[arg(long, required_unless_present = "group", conflicts_with = "group")]
    user: Option<String>,
    /// The access group: name or id.
    #[arg(long)]
    group: Option<String>,
    /// Only on this node. Without a place, the grant is for every node.
    #[arg(long, conflicts_with_all = ["environment", "cluster"])]
    node: Option<String>,
    /// Only on nodes of this environment (id or name).
    #[arg(long, conflicts_with = "cluster")]
    environment: Option<String>,
    /// Only on nodes of this cluster (id, name or abbreviation).
    #[arg(long)]
    cluster: Option<String>,
    /// An account they may use; repeat it for more.
    #[arg(long = "account", short = 'a')]
    accounts: Vec<String>,
    /// Also every other account of the node, except privileged ones (root, a full sudo rule, the docker group).
    #[arg(long)]
    any_account: bool,
    /// The account used when `--login` is left out.
    #[arg(long)]
    default_account: Option<String>,
    /// Allow only this exact command, and no shell; repeat it for more.
    #[arg(long = "command")]
    commands: Vec<String>,
    /// Also allow tunnels to the node's SSH port, where Forge sees neither the account nor the commands.
    #[arg(long)]
    ssh_tunnel: bool,
    /// Ends after this time (`8h`, `30d`); without it the grant stays.
    #[arg(long)]
    expires_in: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum LoginGrantsCmd {
    /// List who may use which account where.
    List,
    /// Let a person or group use accounts on nodes (MFA).
    Add(NewGrantArgs),
    /// Take a login grant away. Sessions that need it end within seconds.
    Remove {
        /// The grant's id, as `forge nodes login-grants list` shows it.
        id: String,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// While grants only report: the logins that enforcing would refuse.
    Findings,
    /// Refuse every login that no grant covers (MFA).
    Enforce {
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Stop refusing: only list the logins that no grant covers (MFA).
    ReportOnly {
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
}

fn listed(items: &[String], none: &str) -> String {
    if items.is_empty() { none.to_owned() } else { items.join(", ") }
}

impl From<&LoginGrant> for Row {
    fn from(g: &LoginGrant) -> Self {
        let accounts = match (g.accounts.is_empty(), g.any_account) {
            (true, true) => "any".to_owned(),
            (false, true) => format!("{}, any other", g.accounts.join(", ")),
            _ => listed(&g.accounts, "none"),
        };

        Self {
            id: g.id.clone(),
            r#for: format!("{} {}", g.grantee.kind, g.grantee.name),
            r#where: format!("{} {}", g.scope.kind, g.scope.name),
            accounts,
            default: g.default_account.clone(),
            commands: listed(&g.commands, "any"),
            shell: g.commands.is_empty(),
            ssh_tunnel: g.ssh_tunnel,
            expires: match g.expires_at {
                _ if g.expired => "expired".to_owned(),
                Some(t) => out::local_datetime(t),
                None => "never".to_owned(),
            },
            ..Self::default()
        }
    }
}

impl From<&NodeAccess> for Row {
    fn from(n: &NodeAccess) -> Self {
        Self {
            r#where: n.node.name.clone(),
            accounts: listed(&n.accounts, "none"),
            default: n.default_account.clone(),
            commands: listed(&n.commands, "any"),
            shell: n.shell,
            ssh_tunnel: n.ssh_tunnel,
            when: match (&n.closed, n.ends_at) {
                (Some(text), _) => format!("not now: {text}"),
                (None, Some(t)) => format!("until {}", out::local_datetime(t)),
                (None, None) => "always".to_owned(),
            },
            ..Self::default()
        }
    }
}

fn show_grants(g: &Global, answer: &Value, grants: &[LoginGrant]) -> Result<()> {
    if g.output.is_machine() {
        out::result(g.output, answer, None);
        return Ok(());
    }

    let rows: Vec<Row> = grants.iter().map(Row::from).collect();
    out::result(g.output, &serde_json::to_value(rows)?, Some(GRANT_COLS));

    Ok(())
}

async fn scope_of(api: &mut Api, a: &NewGrantArgs) -> Result<String> {
    if let Some(n) = &a.node {
        return Ok(format!("server:{}", node_id(api, n).await?));
    }

    if let Some(e) = &a.environment {
        let env = resolve(api, "/api/v1/environments", "", &["name"], "environment", e).await?;

        return Ok(format!("environment:{}", id_of(&env)));
    }

    if let Some(c) = &a.cluster {
        return Ok(format!("cluster:{}", cluster_id(api, c).await?));
    }

    Ok(format!("workspace:{}", id_of(&api.get("/api/v1/workspace").await?)))
}

/// The body of `POST /api/v1/remote-access/login-grants`.
pub(super) fn grant_body(a: NewGrantArgs, scope: String) -> Result<Value> {
    let bad = || CliError::usage("--expires-in: a duration of at least a minute, such as `8h` or `30d`");

    let expires_in_minutes = match &a.expires_in {
        None => None,
        Some(t) => {
            let minutes = parse_lifetime(t).ok().flatten().and_then(|m| u32::try_from(m).ok());

            Some(minutes.filter(|m| *m > 0).ok_or_else(bad)?)
        }
    };

    Ok(serde_json::to_value(NewLoginGrant {
        user: a.user,
        group: a.group,
        scope,
        accounts: a.accounts,
        any_account: a.any_account,
        default_account: a.default_account,
        commands: a.commands,
        ssh_tunnel: a.ssh_tunnel,
        expires_in_minutes,
    })?)
}

async fn set_mode(g: &Global, api: &mut Api, mode: &str) -> Result<()> {
    let body = serde_json::to_value(SetLoginPolicy { mode: mode.to_owned() })?;
    let v = api.put_json(POLICY, &body).await?;

    if g.output.is_machine() {
        out::result(g.output, &v, None);
    } else if mode == "enforce" {
        crate::errln!("Login grants are enforced: a login that no grant covers is refused.");
    } else {
        crate::errln!("Login grants only report: `forge nodes login-grants findings` lists what no grant covers.");
    }

    Ok(())
}

pub async fn login_grants(g: &Global, cmd: LoginGrantsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        LoginGrantsCmd::List => {
            let v = api.get(GRANTS).await?;
            show_grants(g, &v, &Vec::<LoginGrant>::deserialize(&v)?)?;
        }
        LoginGrantsCmd::Add(a) => {
            let scope = scope_of(&mut api, &a).await?;
            let v = api.post(GRANTS, &grant_body(a, scope)?).await?;
            show_grants(g, &v, &[LoginGrant::deserialize(&v)?])?;
        }
        LoginGrantsCmd::Remove { id, yes } => {
            confirm(g, yes, &format!("Remove login grant {id}? Sessions that need it end within seconds"))?;
            api.call(reqwest::Method::DELETE, &format!("{GRANTS}/{}", enc(&id)), None).await?;
            out::result(g.output, &serde_json::to_value(Removed { removed: id })?, None);
        }
        LoginGrantsCmd::Findings => {
            let v = api.get(POLICY).await?;

            if v["mode"] == "enforce" && !g.output.is_machine() {
                crate::errln!("Login grants are enforced, so nothing is collected: a login without one is refused.");
                return Ok(());
            }

            out::result(g.output, &v["findings"], (!g.output.is_machine()).then_some(FINDING_COLS));
        }
        LoginGrantsCmd::Enforce { yes } => {
            let n = api.get(POLICY).await?["findings"].as_array().map_or(0, Vec::len);
            confirm(
                g,
                yes,
                &format!(
                    "Refuse logins that no grant covers? {n} kind(s) of login seen so far would stop working \
                     (`forge nodes login-grants findings`)"
                ),
            )?;
            set_mode(g, &mut api, "enforce").await?;
        }
        LoginGrantsCmd::ReportOnly { yes } => {
            confirm(g, yes, "Let everybody with `terminal.open` use every account again?")?;
            set_mode(g, &mut api, "report").await?;
        }
    }

    Ok(())
}

/// `forge nodes access`: where a person may connect, and as whom.
pub async fn access(g: &Global, user: Option<String>, node: Option<String>) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let mut query = Vec::new();

    if let Some(u) = &user {
        query.push(format!("user={}", enc(u)));
    }

    if let Some(n) = &node {
        query.push(format!("server={}", node_id(&mut api, n).await?));
    }

    let v = api.get(&format!("/api/v1/remote-access/access?{}", query.join("&"))).await?;

    if g.output.is_machine() {
        out::result(g.output, &v, None);
        return Ok(());
    }

    let report = AccessReport::deserialize(&v)?;
    let rows: Vec<Row> = report.nodes.iter().map(Row::from).collect();
    out::result(g.output, &serde_json::to_value(rows)?, Some(ACCESS_COLS));

    if !report.enforced {
        crate::errln!("Login grants only report for now: every account of these nodes still works.");
    }

    Ok(())
}

/// The account to connect with when none is named. `None`: this server has
/// no login grants, or they leave the choice to the old rule.
pub(crate) fn granted_login(access: &Value, saved: &[&str]) -> Result<Option<String>> {
    let node = &access["nodes"][0];

    if let Some(d) = node["default_account"].as_str() {
        return Ok(Some(d.to_owned()));
    }

    if access["enforced"] != true {
        return Ok(None);
    }

    let accounts: Vec<&str> = node["accounts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let usual = saved.iter().chain(&["root"]).find(|l| accounts.contains(l));

    match usual {
        Some(l) => Ok(Some((*l).to_owned())),
        None if accounts.is_empty() => Err(CliError::new(
            Exit::Denied,
            "you have no login grant on this node; ask an administrator for one (`forge nodes login-grants add`)",
        )
        .with_code("login_not_granted")),
        None => Err(CliError::usage(format!("name the account with --login; you may use: {}", accounts.join(", ")))),
    }
}
