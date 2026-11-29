//! Opening the node's own ports to its containers when a raw `iptables`
//! INPUT chain would refuse them (Oracle's Ubuntu images end INPUT with a
//! `REJECT`; ufw's default deny does the same). Runs in the root helper.
//!
//! Each rule accepts only traffic that comes in on the Docker bridge and is
//! addressed to its gateway. nftables rule sets are only inspected: a
//! blocking input chain Forge did not open is reported on the node page,
//! never edited.

use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::process::Command;

/// Marks the rules Forge adds, so they can be told apart.
const COMMENT: &str = "forge-node-port";
const TIMEOUT: Duration = Duration::from_secs(10);

/// The Docker bridge the containers come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bridge {
    /// The bridge interface, `docker0` unless Docker was told otherwise.
    pub iface: String,
    /// Its gateway address, where the node's listeners bind.
    pub gateway: Ipv4Addr,
}

/// The iptables rule that lets containers reach `bridge:port` over `proto`.
fn rule(bridge: &Bridge, proto: &str, port: u16) -> Vec<String> {
    [
        "-i",
        &bridge.iface,
        "-d",
        &bridge.gateway.to_string(),
        "-p",
        proto,
        "--dport",
        &port.to_string(),
        "-m",
        "comment",
        "--comment",
        COMMENT,
        "-j",
        "ACCEPT",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// Lets `proto` traffic from the bridge to its gateway's `port` through
/// INPUT when the chain would otherwise drop or reject it. Idempotent, so
/// the helper calls it again after a firewall reload; the rule is not saved
/// and comes back after a reboot the same way. Returns whether a rule was
/// added.
///
/// # Errors
/// When `iptables` fails to add the rule.
pub async fn allow_to(bridge: &Bridge, proto: &str, port: u16) -> Result<bool, String> {
    let Ok(chain) = iptables(&["-S", "INPUT"]).await else {
        // No iptables: nothing to do here.
        return Ok(false);
    };

    if !blocks_by_default(&chain) {
        return Ok(false);
    }

    let rule = rule(bridge, proto, port);
    let check: Vec<&str> = ["-C", "INPUT"].into_iter().chain(rule.iter().map(String::as_str)).collect();

    if iptables(&check).await.is_ok() {
        return Ok(false);
    }

    let insert: Vec<&str> = ["-I", "INPUT", "1"].into_iter().chain(rule.iter().map(String::as_str)).collect();
    iptables(&insert).await?;

    Ok(true)
}

/// Why containers cannot reach `bridge:port` (TCP) through the host
/// firewall, or `None` when nothing blocks it: the iptables INPUT chain
/// refuses it and Forge's exact rule is missing, or an nftables input chain
/// Forge does not manage drops or rejects by default. Shown as the
/// `log_listener_blocked` node fact.
pub async fn problem(bridge: &Bridge, port: u16) -> Option<String> {
    let chain = iptables(&["-S", "INPUT"]).await.ok();

    if let Some(chain) = &chain
        && blocks_by_default(chain)
    {
        let rule = rule(bridge, "tcp", port);
        let check: Vec<&str> = ["-C", "INPUT"].into_iter().chain(rule.iter().map(String::as_str)).collect();

        if iptables(&check).await.is_err() {
            return Some(format!(
                "the iptables INPUT chain refuses containers on {}:{port} and Forge's rule is missing",
                bridge.gateway
            ));
        }
    }

    let ruleset = nft(&["list", "ruleset"]).await.ok()?;
    let tables = nft_blocking_tables(&ruleset, chain.is_some());

    (!tables.is_empty()).then(|| {
        format!(
            "the nftables input chain of {} may refuse containers on {}:{port}; Forge does not edit nftables: allow TCP {port} in on {}",
            tables.join(", "),
            bridge.gateway,
            bridge.iface
        )
    })
}

/// Whether an INPUT chain (as `iptables -S INPUT` prints it) drops what no
/// rule accepts: a DROP policy, or a catch-all REJECT/DROP or ufw chain.
#[must_use]
pub fn blocks_by_default(chain: &str) -> bool {
    chain.lines().any(|l| {
        let l = l.trim();
        let catch_all =
            |target: &str| l == format!("-A INPUT -j {target}") || l.starts_with(&format!("-A INPUT -j {target} "));

        l == "-P INPUT DROP" || catch_all("REJECT") || catch_all("DROP") || l.starts_with("-A INPUT -j ufw-")
    })
}

/// The nftables tables (`family name`) with an input hook chain that drops
/// or rejects by default. With `iptables` present, its own `ip`/`ip6`
/// `filter` tables are left out: Forge reads and opens those through
/// `iptables` (also when it is the nft-backed one).
#[must_use]
pub fn nft_blocking_tables(ruleset: &str, iptables: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut table = String::new();
    let (mut input, mut blocks) = (false, false);

    let mut close_chain = |table: &str, input: &mut bool, blocks: &mut bool| {
        let managed = iptables && matches!(table, "ip filter" | "ip6 filter");

        if *input && *blocks && !managed && !out.contains(&table.to_owned()) {
            out.push(table.to_owned());
        }

        *input = false;
        *blocks = false;
    };

    for line in ruleset.lines().map(str::trim) {
        if let Some(t) = line.strip_prefix("table ").and_then(|t| t.strip_suffix(" {")) {
            table = t.to_owned();
        } else if line.starts_with("chain ") {
            close_chain(&table, &mut input, &mut blocks);
        } else if line.contains("hook input") {
            input = true;
            blocks |= line.contains("policy drop");
        } else if line == "drop" || line == "reject" || line.starts_with("reject with") {
            blocks = true;
        } else if line == "}" {
            close_chain(&table, &mut input, &mut blocks);
        }
    }

    out
}

async fn iptables(args: &[&str]) -> Result<String, String> {
    run("iptables", args).await
}

async fn nft(args: &[&str]) -> Result<String, String> {
    run("nft", args).await
}

async fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = tokio::time::timeout(TIMEOUT, Command::new(program).args(args).output())
        .await
        .map_err(|_| format!("{program} timed out"))?
        .map_err(|e| format!("{program}: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{Bridge, blocks_by_default, nft_blocking_tables, rule};

    /// Found on the lab: an Oracle Ubuntu image's INPUT chain ends with a
    /// REJECT, so containers could not reach the log listener on 5341.
    #[test]
    fn a_final_reject_or_drop_policy_blocks() {
        let oracle = "-P INPUT ACCEPT\n-A INPUT -m state --state RELATED,ESTABLISHED -j ACCEPT\n-A INPUT -p tcp -m state --state NEW -m tcp --dport 22 -j ACCEPT\n-A INPUT -j REJECT --reject-with icmp-host-prohibited\n";
        assert!(blocks_by_default(oracle));

        // `iptables -S` always prints the reject type, here the default one.
        assert!(blocks_by_default("-P INPUT ACCEPT\n-A INPUT -j REJECT --reject-with icmp-port-unreachable\n"));
        assert!(blocks_by_default("-P INPUT ACCEPT\n-A INPUT -j DROP\n"));
        assert!(blocks_by_default("-P INPUT DROP\n"));
        assert!(blocks_by_default("-P INPUT ACCEPT\n-A INPUT -j ufw-before-input\n"));
        assert!(!blocks_by_default("-P INPUT ACCEPT\n"));
        assert!(
            !blocks_by_default("-P INPUT ACCEPT\n-A INPUT -p tcp --dport 23 -j REJECT --reject-with tcp-reset\n"),
            "a rule for one port is not a catch-all"
        );
    }

    #[test]
    fn the_rule_only_takes_the_bridge() {
        let b = Bridge { iface: "docker0".into(), gateway: "172.17.0.1".parse().unwrap_or_else(|_| unreachable!()) };
        let r = rule(&b, "udp", 5514).join(" ");
        assert_eq!(r, "-i docker0 -d 172.17.0.1 -p udp --dport 5514 -m comment --comment forge-node-port -j ACCEPT");
    }

    #[test]
    fn blocking_nft_input_chains_are_found() {
        let firewalld = "table inet firewalld {\n\tchain filter_INPUT {\n\t\ttype filter hook input priority filter + 10; policy accept;\n\t\tct state established,related accept\n\t\treject with icmpx admin-prohibited\n\t}\n}\n";
        assert_eq!(nft_blocking_tables(firewalld, true), ["inet firewalld"]);

        let policy = "table inet filter {\n\tchain input {\n\t\ttype filter hook input priority 0; policy drop;\n\t}\n\tchain forward {\n\t\ttype filter hook forward priority 0; policy drop;\n\t}\n}\n";
        assert_eq!(nft_blocking_tables(policy, false), ["inet filter"]);

        // iptables-nft's own table is read through iptables instead.
        let iptables_nft = "table ip filter {\n\tchain INPUT {\n\t\ttype filter hook input priority filter; policy accept;\n\t\tcounter packets 0 bytes 0 reject\n\t\treject\n\t}\n}\n";
        assert!(nft_blocking_tables(iptables_nft, true).is_empty());
        assert_eq!(nft_blocking_tables(iptables_nft, false), ["ip filter"]);

        let open =
            "table inet filter {\n\tchain input {\n\t\ttype filter hook input priority 0; policy accept;\n\t}\n}\n";
        assert!(nft_blocking_tables(open, false).is_empty());
    }
}
