//! `forge nodes direct-logins`: who can log in without Forge (D-338).

use forge_api_types::remote_access::DirectLogins;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::node_id;
use crate::{Global, connect, target};

const COLS: &[Col] = &[("NODE", "/node"), ("ACCOUNT", "/account"), ("KEYS", "/keys"), ("PASSWORD", "/password")];

/// One account, or what is known about a node without any.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Row {
    node: String,
    account: String,
    keys: Option<u32>,
    password: Option<bool>,
}

fn rows(nodes: Vec<DirectLogins>) -> Vec<Row> {
    let mut out = Vec::new();

    for n in nodes {
        let node = n.node.name;
        let alone = |text: &str| Row { node: node.clone(), account: text.to_owned(), keys: None, password: None };

        match n.accounts {
            None => out.push(alone("not known: update the agent (Linux only)")),
            Some(a) if a.is_empty() => out.push(alone("none")),
            Some(a) => out.extend(a.into_iter().map(|a| Row {
                node: node.clone(),
                account: a.name,
                keys: Some(a.keys),
                password: Some(a.password),
            })),
        }
    }

    out
}

pub async fn direct_logins(g: &Global, node: Option<String>) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    let query = match &node {
        Some(n) => format!("?server={}", node_id(&mut api, n).await?),
        None => String::new(),
    };

    let v = api.get(&format!("/api/v1/remote-access/direct-logins{query}")).await?;

    if g.output.is_machine() {
        out::result(g.output, &v, None);
        return Ok(());
    }

    let rows = rows(Vec::<DirectLogins>::deserialize(&v)?);
    out::result(g.output, &serde_json::to_value(rows)?, Some(COLS));

    Ok(())
}

#[cfg(test)]
mod tests {
    use forge_api_types::remote_access::{DirectLoginAccount, Named};

    use super::*;

    #[test]
    fn a_silent_node_is_not_shown_as_safe() {
        let node = |name: &str| Named { kind: "server".into(), id: "1".into(), name: name.into() };
        let ann = DirectLoginAccount { name: "ann".into(), keys: 2, password: false };
        let got = rows(vec![
            DirectLogins { node: node("lab-a"), accounts: None },
            DirectLogins { node: node("lab-b"), accounts: Some(vec![]) },
            DirectLogins { node: node("lab-c"), accounts: Some(vec![ann]) },
        ]);

        assert!(got[0].account.starts_with("not known"));
        assert_eq!((got[1].account.as_str(), got[1].keys), ("none", None));
        assert_eq!((got[2].account.as_str(), got[2].keys, got[2].password), ("ann", Some(2), Some(false)));
    }
}
