//! Opening the node's own ports to its containers when a raw `iptables`
//! INPUT chain would refuse them (Oracle's Ubuntu images end INPUT with a
//! `REJECT`; ufw's default deny does the same). Runs in the root helper.
//!
//! Each rule accepts only traffic that comes in on a container bridge (the
//! default bridge, a Compose network or the cluster container network) and
//! is addressed to the default bridge's gateway, where `forge-node` points. nftables rule sets are only inspected: a
//! blocking input chain Forge did not open is reported on the node page,
//! never edited.

use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::process::Command;

use super::error::{FabricError, FabricResult};
use crate::error::AgentResult;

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

/// Interfaces of Docker's user-defined bridges (Compose networks), as an
/// iptables wildcard.
const USER_BRIDGES: &str = "br-+";

/// Interfaces container traffic to the gateway can come in on. A container
/// reaches `forge-node` through its own default gateway, which for a stack
/// service is the stack's network or the cluster container network, never
/// the default bridge.
fn ingress_ifaces(bridge: &Bridge) -> Vec<String> {
    let mesh = format!("{}+", forge_catalog::fabric::NETWORK_BRIDGE_PREFIX);

    vec![bridge.iface.clone(), USER_BRIDGES.to_owned(), mesh]
}

/// The iptables rules that let containers reach `bridge:port` over `proto`,
/// one for each interface of [`ingress_ifaces`].
fn rules(bridge: &Bridge, proto: &str, port: u16) -> Vec<Vec<String>> {
    ingress_ifaces(bridge).iter().map(|iface| rule(iface, bridge.gateway, proto, port)).collect()
}

/// The iptables rule that lets traffic in on `iface` reach `gateway:port`.
fn rule(iface: &str, gateway: Ipv4Addr, proto: &str, port: u16) -> Vec<String> {
    [
        "-i",
        iface,
        "-d",
        &gateway.to_string(),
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

/// Lets `proto` traffic from the container bridges to the gateway's `port`
/// through INPUT when the chain would otherwise drop or reject it.
/// Idempotent, so the helper calls it again after a firewall reload; the
/// rules are not saved and come back after a reboot the same way. Returns
/// whether a rule was added.
///
/// # Errors
/// When `iptables` fails to add the rule.
pub async fn allow_to(bridge: &Bridge, proto: &str, port: u16) -> AgentResult<bool> {
    let Ok(chain) = iptables(&["-S", "INPUT"]).await else {
        // No iptables: nothing to do here.
        return Ok(false);
    };

    if !blocks_by_default(&chain) {
        return Ok(false);
    }

    let mut added = false;

    for rule in rules(bridge, proto, port) {
        if has_rule(&rule).await {
            continue;
        }

        let insert: Vec<&str> = ["-I", "INPUT", "1"].into_iter().chain(rule.iter().map(String::as_str)).collect();
        iptables(&insert).await?;
        added = true;
    }

    Ok(added)
}

/// Whether the INPUT chain already holds `rule`.
async fn has_rule(rule: &[String]) -> bool {
    let check: Vec<&str> = ["-C", "INPUT"].into_iter().chain(rule.iter().map(String::as_str)).collect();

    iptables(&check).await.is_ok()
}

/// Why containers cannot reach `bridge:port` (TCP) through the host
/// firewall, or `None` when nothing blocks it: the iptables INPUT chain
/// refuses it and one of Forge's exact rules is missing, or an nftables input chain
/// Forge does not manage drops or rejects by default. Shown as the
/// `log_listener_blocked` node fact.
pub async fn problem(bridge: &Bridge, port: u16) -> Option<String> {
    let chain = iptables(&["-S", "INPUT"]).await.ok();

    if let Some(chain) = &chain
        && blocks_by_default(chain)
    {
        let mut missing = false;

        for rule in rules(bridge, "tcp", port) {
            missing |= !has_rule(&rule).await;
        }

        if missing {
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
            ingress_ifaces(bridge).join(", ")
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

async fn iptables(args: &[&str]) -> FabricResult<String> {
    run("iptables", args).await
}

async fn nft(args: &[&str]) -> FabricResult<String> {
    run("nft", args).await
}

async fn run(program: &str, args: &[&str]) -> FabricResult<String> {
    let out = tokio::time::timeout(TIMEOUT, Command::new(program).args(args).output())
        .await
        .map_err(|_| FabricError::FirewallTimedOut { program: program.to_owned() })?
        .map_err(|e| FabricError::spawn(program, e))?;

    if !out.status.success() {
        return Err(FabricError::ProgramFailed { output: String::from_utf8_lossy(&out.stderr).trim().to_owned() });
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{Bridge, blocks_by_default, nft_blocking_tables, rules};
    use crate::error::seen;

    /// The kinds of a failed firewall command, as the helper reports them.
    #[tokio::test]
    async fn command_failure_kinds_are_pinned() {
        let e = super::run("sh", &["-c", "echo out; echo ' refused ' >&2; exit 1"]).await.unwrap_err();
        assert_eq!(seen(e), ("Tool", "refused".to_owned()));

        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("no-such-program").display().to_string();
        let gone = std::io::Error::from_raw_os_error(2);
        assert_eq!(seen(super::run(&missing, &[]).await.unwrap_err()), ("IoAt", format!("{missing}: {gone}")));
    }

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

    /// Stack containers reach `forge-node` through their own gateway: a
    /// Compose bridge (`br-…`) or the cluster container network (`fg…`).
    #[test]
    fn the_rules_take_only_container_bridges_to_the_gateway() {
        let b = Bridge { iface: "docker0".into(), gateway: "172.17.0.1".parse().unwrap_or_else(|_| unreachable!()) };
        let r: Vec<String> = rules(&b, "udp", 5514).iter().map(|r| r.join(" ")).collect();
        let tail = "-d 172.17.0.1 -p udp --dport 5514 -m comment --comment forge-node-port -j ACCEPT";

        assert_eq!(r, [format!("-i docker0 {tail}"), format!("-i br-+ {tail}"), format!("-i fg+ {tail}")]);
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
