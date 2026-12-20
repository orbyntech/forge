---
title: Network ports
description: Every port Forge listens on, on the control plane and on nodes, with its direction, binding, protocol and the setting that changes it.
sidebar:
  order: 10
---

This page lists the ports Forge opens, who connects to them and how to
change them. Use it to write firewall rules between nodes and the control
plane.

## Control plane

| Port | Protocol | Listener | Who connects | Default bind | Setting |
| --- | --- | --- | --- | --- | --- |
| `3880/tcp` | HTTP | API, console, `/mcp`, installer downloads, off-fleet log ingest (`POST /api/events/raw`, `/v1/logs`, `/api/ingest/ndjson`, `/loki/api/v1/push`, `/_bulk`) | Browsers, the `forge` CLI, API clients, nodes during install | `127.0.0.1:3880` (the installers write `0.0.0.0:3880`) | `api_listen` |
| `3843/tcp` | HTTP/2 over mTLS | Agent hub: enrollment, heartbeats, commands, port tunnels | Every node's agent | `0.0.0.0:3843` | `agent_listen` |
| `3832/tcp` | HTTP/2 over mTLS | Analytics worker spool uploads (`POST /agent/v1/spool`) | Every node's agent, while analytics is on | `0.0.0.0:3832` | `[analytics] worker_agent_listen` |
| `2022/tcp` | SSH (SFTP) | SFTP gateway for temporary access | SFTP clients | `0.0.0.0:2022`, only when `[sftp] enabled` | `[sftp] listen` |
| `18123/tcp` | HTTP | Embedded analytics engine | The analytics worker only | `127.0.0.1` | `[analytics] embedded_port` |

:::note[Upgrading an older install]
Updates do not rewrite `forge.toml`, and an older install keeps its ports:
`api_listen` on `8080` and `agent_listen` on `7443`, which the installer wrote
into `forge.toml`, and the analytics upload port on `55132`, which is still the
built-in default when `forge.toml` names none. Only new installs get `3880`,
`3843` and `3832`, which the installer writes into `forge.toml`.
:::

The analytics worker's control channel to `forge-server` is a Unix socket
on Linux and a loopback TCP port on Windows; it needs no firewall rule.

:::caution
Nodes must reach both `3843/tcp` and `3832/tcp` on the control plane.
With `3832/tcp` blocked, nodes stay online and keep working, but their
history, top processes, container output and application logs stay in
the node's spool until the port opens. A spool that fills drops its
oldest files.
:::

`3832/tcp` accepts only clients with a certificate from Forge's internal
CA whose node is enrolled and active, and only the node's current
certificate: one replaced at renewal is refused. The worker gets its own
server certificate (valid 90 days) from `forge-server` at each start, and a
new one at two thirds of its life while it runs, without a restart. Its
names are `agent_hostnames`, so the host in `[analytics] worker_agent_url`
must be one of them.

## Nodes

Agents dial out. A node needs no inbound port from the control plane,
unless you enable its Docker Engine API endpoint.

| Port | Protocol | Listener | Who connects | Bind | Platforms |
| --- | --- | --- | --- | --- | --- |
| `5341/tcp` | HTTP | Local log listener: `POST /api/events/raw` (Seq), `/v1/logs` (OTLP/HTTP, protobuf or JSON; no gRPC), `/api/ingest/ndjson`, `/loki/api/v1/push` and `/_bulk`. See [Log ingest formats](/docs/reference/log-ingest-formats/) | Apps on the node (host processes and containers) | `127.0.0.1` and the Docker bridge gateway (a private IPv4 such as `172.17.0.1`). Never a wildcard address | Linux; Windows on loopback only |
| `5514/udp`, `5514/tcp` | Syslog (RFC 5424, RFC 3164; TCP newline or octet-counted framing) | Syslog receiver, no key: messages are attributed by their app name. See [Log ingest formats: syslog](/docs/reference/log-ingest-formats/#syslog-node-receiver) | Processes and containers on the node | The same addresses as `5341/tcp`. Never a wildcard address | Linux; Windows on loopback only |
| `12201/udp`, `12201/tcp` | GELF (UDP plain, gzip, zlib or chunked; TCP NUL-terminated) | GELF receiver, no key: messages are attributed by `_service` or `_forge.app`. See [Log ingest formats: GELF](/docs/reference/log-ingest-formats/#gelf-node-receiver) | Processes and containers on the node, Docker's `gelf` log driver | The same addresses as `5341/tcp`. Never a wildcard address | Linux; Windows on loopback only |
| `2376/tcp` | HTTPS (mutual TLS) | Docker Engine API, opt-in per node | The control plane | The node address you choose when you enable it | Linux |

`5341/tcp`, `5514` and `12201` are not reachable from the network, so you
add no firewall rule for them. The node has an optional extra listen
address for the three listeners, but the server never sets one, so
devices elsewhere on the network cannot send syslog or GELF to a node. Relay
them through a syslog daemon on the node instead.

These three ports (`5341/tcp`, `5514/tcp`, `5514/udp`, `12201/tcp` and
`12201/udp`) are reserved on every node. Forge refuses to save a service
that publishes one of them as a host port, or a systemd service that
listens on one, and a deploy of an older service that does fails before it
creates a container. See
[Host ports Forge reserves](/docs/guides/services/#host-ports-forge-reserves).

:::caution
The syslog and GELF receivers check no credential. Any process on the node,
and any container through the bridge gateway, can write events into any
service on that node by naming it. See
[Security model: syslog and GELF receivers](/docs/concepts/security-model/#syslog-and-gelf-receivers).
:::

Containers reach the listeners as `forge-node`: Forge adds
`--add-host forge-node:host-gateway` to the containers and compose stack
services it deploys. See
[Send and search service logs](/docs/guides/application-logs/).

Container traffic to the bridge gateway passes the host's `INPUT` chain.
When a raw `iptables` `INPUT` chain refuses by default (a `DROP` policy, a
final `REJECT` or `DROP` rule, or a ufw chain), the root helper inserts
rules at the top for `5341/tcp`, `5514` and `12201` (UDP and TCP), one for
each kind of container bridge:

```text
-A INPUT -i docker0 -d <bridge-gateway> -p tcp --dport 5341 -m comment --comment forge-node-port -j ACCEPT
-A INPUT -i br-+ -d <bridge-gateway> -p tcp --dport 5341 -m comment --comment forge-node-port -j ACCEPT
-A INPUT -i fg+ -d <bridge-gateway> -p tcp --dport 5341 -m comment --comment forge-node-port -j ACCEPT
```

A container reaches `forge-node` through its own default gateway, so its
traffic arrives on the bridge of that network: the Docker bridge (`docker0`,
or the name Docker was configured with) for a single container, the
stack's Compose network (`br-…`) for a compose stack service, or a
[cluster container network](/docs/guides/cluster-network/#container-network)
(`fg…`). The rules take only traffic that arrives on one of these bridges
and is addressed to the bridge gateway. The helper does not save them: it
checks again every 5 minutes, so the rules come back within 5 minutes of a
reboot or a firewall reload (`ufw reload`, `iptables-restore`). When an
exact `5341/tcp` rule is missing, or an nftables `input` chain that Forge does not
manage drops or rejects by default (for example firewalld's `inet
firewalld` table, or an `inet filter` table), the node reports the
`log_listener_blocked` fact and the node page shows a warning. Forge reads
nftables but never edits it: allow the port there yourself. Container stdout and stderr are still collected
either way; only structured logs sent to `forge-node:5341` are affected.

The helper opens only Forge's own ports. When containers reach another
service on the host through such a firewall, for example a database on the
bridge gateway, allow that port in on the same bridges yourself, for
example with ufw:

```sh
sudo ufw allow in on docker0 to <bridge-gateway> port <port> proto tcp
sudo ufw allow in on <compose-bridge> to <bridge-gateway> port <port> proto tcp
```

`ip -br link show type bridge` lists the bridges on the node.

The agent reads the bridge gateway from the Docker engine. When that
address is not on the host (a node that itself runs in a container and
uses the host's Docker socket), the agent logs one `INFO` line, serves
`127.0.0.1` only, and tries again only when the engine reports another
gateway. Containers on such a node cannot reach `forge-node:5341`. Any
other bind failure, such as a port in use, is logged once as a warning and
retried after 1, 2, 4 and 8 minutes, then every 15 minutes.

## Firewall rules

| From | To | Port | Needed for |
| --- | --- | --- | --- |
| Operators and API clients | Control plane | `3880/tcp` (or your TLS proxy's port) | Console, API, CLI |
| Nodes | Control plane | `3880/tcp` (or `node_public_url`'s port) | Installer and agent downloads |
| Nodes | Control plane | `3843/tcp` | Agent link |
| Nodes | Control plane | `3832/tcp` | Analytics uploads |
| Off-fleet apps | Control plane | `3880/tcp` (or your TLS proxy's port) | Log ingest from machines that are not nodes |

What the installers open: see
[Server installer](/docs/reference/cli/server-installer/#what-it-does).
The installers open the ports of `api_listen`, `agent_listen` and
`[analytics] worker_agent_listen` from `forge.toml` (by default `3880/tcp`,
`3843/tcp` and `3832/tcp`) in the host firewall: firewalld, ufw or plain
iptables rules on Linux, Windows Firewall on Windows. Open them in any network
or cloud firewall between the nodes and the server yourself (security group,
security list).

Nodes reach `3843/tcp` and `3832/tcp` on any address of the control plane:
agents check the server's pinned key, not its name. Each node uses the
address it installed from, so nodes on different networks can use different
IPs of the same server.

## Restrict access

The listeners bind `0.0.0.0`, so they accept connections on every interface.
Three layers decide who may connect. Narrow each to the networks that need it.

### Cloud firewall

In the security group or security list of the control plane, allow:

| Port | Source |
| --- | --- |
| `3880/tcp` | Your operators' networks, and the node networks during install |
| `3843/tcp`, `3832/tcp` | The node networks only |

Deny everything else inbound.

### Host firewall

The installers open the three Forge ports to everyone. Replace those rules
with ones that name the source networks. Use your own ranges in place of the
examples `192.0.2.0/24` (nodes) and `198.51.100.0/24` (operators).

**ufw** (Debian, Ubuntu):

```sh
sudo ufw delete allow 3880/tcp
sudo ufw delete allow 3843/tcp
sudo ufw delete allow 3832/tcp
sudo ufw allow from 198.51.100.0/24 to any port 3880 proto tcp
sudo ufw allow from 192.0.2.0/24 to any port 3880 proto tcp
sudo ufw allow from 192.0.2.0/24 to any port 3843 proto tcp
sudo ufw allow from 192.0.2.0/24 to any port 3832 proto tcp
```

**firewalld** (RHEL, Rocky, Alma, Fedora):

```sh
sudo firewall-cmd --permanent --remove-port=3880/tcp --remove-port=3843/tcp --remove-port=3832/tcp
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="198.51.100.0/24" port port="3880" protocol="tcp" accept'
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="192.0.2.0/24" port port="3880" protocol="tcp" accept'
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="192.0.2.0/24" port port="3843" protocol="tcp" accept'
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="192.0.2.0/24" port port="3832" protocol="tcp" accept'
sudo firewall-cmd --reload
```

**iptables** (other Linux, for example Oracle Cloud images): the installer
adds its accept rules only when the `INPUT` chain ends in a `REJECT` or `DROP`
rule or has a `DROP` policy. Delete them and insert rules that name the
source; the existing reject still catches everyone else.

```sh
for port in 3880 3843 3832; do
  sudo iptables -D INPUT -p tcp -m state --state NEW --dport "$port" -j ACCEPT
done
sudo iptables -I INPUT 1 -p tcp -s 198.51.100.0/24 --dport 3880 -j ACCEPT
for port in 3880 3843 3832; do
  sudo iptables -I INPUT 1 -p tcp -s 192.0.2.0/24 --dport "$port" -j ACCEPT
done
sudo iptables -L INPUT -n --line-numbers
```

Repeat with `ip6tables` for IPv6, then save the rules where your
distribution keeps them (`iptables-save > /etc/iptables/rules.v4`, or
`/etc/sysconfig/iptables` on RHEL-likes).

### Forge access lists

`[security.access]` in `forge.toml` limits client addresses on `3880` after
the firewall lets them through. It does not apply to the agent ports.

```toml
[security.access]
allow = ["127.0.0.1", "::1", "198.51.100.0/24"]
nodes_allow = ["192.0.2.0/24"]
```

See [Access lists and rate limits](/docs/reference/configuration/#access-lists-and-rate-limits)
for every key. To limit which **names** the console answers on, see
[Allowed hosts](/docs/reference/configuration/#allowed-hosts).

:::caution
Keep SSH to the control plane open while you change these rules, so a
mistake does not lock you out.
:::

## Related

- [Configuration](/docs/reference/configuration/)
- [Agent protocol](/docs/reference/agent-protocol/)
- [Docker Engine API](/docs/concepts/docker-engine-api/)
