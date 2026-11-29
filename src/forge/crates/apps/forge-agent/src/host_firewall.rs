//! Opening the node's own ports to its containers when a raw `iptables`
//! INPUT chain would refuse them (Oracle's Ubuntu images end INPUT with a
//! `REJECT`; ufw's default deny does the same). Runs in the root helper.

use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::process::Command;

/// Marks the rules Forge adds, so they can be told apart.
const COMMENT: &str = "forge-node-port";
const TIMEOUT: Duration = Duration::from_secs(10);

/// Lets traffic to `dest:port` (a bridge gateway address) through INPUT
/// when the chain would otherwise drop or reject it. Idempotent; the rule is
/// not saved, so the helper adds it again after a reboot. Returns whether a
/// rule was added.
///
/// # Errors
/// When `iptables` fails to add the rule.
pub async fn allow_to(dest: Ipv4Addr, port: u16) -> Result<bool, String> {
    let Ok(chain) = iptables(&["-S", "INPUT"]).await else {
        // No iptables: nothing to do here.
        return Ok(false);
    };

    if !blocks_by_default(&chain) {
        return Ok(false);
    }

    let dest = dest.to_string();
    let port = port.to_string();
    let rule = ["-d", &dest, "-p", "tcp", "--dport", &port, "-m", "comment", "--comment", COMMENT, "-j", "ACCEPT"];
    let check: Vec<&str> = ["-C", "INPUT"].into_iter().chain(rule).collect();

    if iptables(&check).await.is_ok() {
        return Ok(false);
    }

    let insert: Vec<&str> = ["-I", "INPUT", "1"].into_iter().chain(rule).collect();
    iptables(&insert).await?;

    Ok(true)
}

/// Why containers cannot reach `dest:port` through the host firewall, or
/// `None` when nothing blocks it (no blocking INPUT chain, or Forge's rule
/// is in place). Shown as the `log_listener_blocked` node fact.
pub async fn problem(dest: Ipv4Addr, port: u16) -> Option<String> {
    let Ok(chain) = iptables(&["-S", "INPUT"]).await else {
        return nft_blocks().await.then(|| {
            format!("an nftables input chain may refuse containers on {dest}:{port}; allow TCP {port} from docker0")
        });
    };

    if !blocks_by_default(&chain) || chain.contains(COMMENT) {
        return None;
    }

    Some(format!("the iptables INPUT chain refuses containers on {dest}:{port} and Forge's rule is missing"))
}

/// Whether a pure nftables input chain drops or rejects by default.
async fn nft_blocks() -> bool {
    let out =
        tokio::time::timeout(TIMEOUT, Command::new("nft").args(["list", "chain", "inet", "filter", "input"]).output())
            .await;

    match out {
        Ok(Ok(o)) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            text.contains("policy drop") || text.lines().any(|l| matches!(l.trim(), "reject" | "drop"))
        }
        _ => false,
    }
}

/// Whether an INPUT chain (as `iptables -S INPUT` prints it) drops what no
/// rule accepts: a DROP policy, or a catch-all REJECT/DROP or ufw chain.
#[must_use]
pub fn blocks_by_default(chain: &str) -> bool {
    chain.lines().any(|l| {
        let l = l.trim();
        l == "-P INPUT DROP"
            || l == "-A INPUT -j REJECT --reject-with icmp-host-prohibited"
            || l == "-A INPUT -j REJECT"
            || l == "-A INPUT -j DROP"
            || l.starts_with("-A INPUT -j ufw-")
    })
}

async fn iptables(args: &[&str]) -> Result<String, String> {
    let out = tokio::time::timeout(TIMEOUT, Command::new("iptables").args(args).output())
        .await
        .map_err(|_| "iptables timed out".to_owned())?
        .map_err(|e| format!("iptables: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::blocks_by_default;

    /// Found on the lab: an Oracle Ubuntu image's INPUT chain ends with a
    /// REJECT, so containers could not reach the log listener on 5341.
    #[test]
    fn a_final_reject_or_drop_policy_blocks() {
        let oracle = "-P INPUT ACCEPT\n-A INPUT -m state --state RELATED,ESTABLISHED -j ACCEPT\n-A INPUT -p tcp -m state --state NEW -m tcp --dport 22 -j ACCEPT\n-A INPUT -j REJECT --reject-with icmp-host-prohibited\n";
        assert!(blocks_by_default(oracle));
        assert!(blocks_by_default("-P INPUT DROP\n"));
        assert!(blocks_by_default("-P INPUT ACCEPT\n-A INPUT -j ufw-before-input\n"));
        assert!(!blocks_by_default("-P INPUT ACCEPT\n"));
    }
}
