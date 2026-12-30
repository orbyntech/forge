---
title: Alert rule templates
description: Every ready-made alert rule Forge offers, with its subject, scope, severity and full condition.
sidebar:
  order: 9
---

Forge ships ready-made alert rules for nodes, services, databases and
certificates. This page lists every template with its full condition. The
server holds the one definition: `GET /api/v1/alert-rule-templates` and
`forge alerts templates` return the same list. To use them, see
[Create alerts from templates](/docs/guides/alert-templates/). For what each
subject means, see the [subjects table](/docs/concepts/alerts/#subjects).

A rule made from a template is an ordinary rule: you can change its name,
severity, scope and condition before or after you save it.

## Fields

| Field | Type | Description |
| --- | --- | --- |
| `id` | string | Stable identifier, such as `node-disk-filling` |
| `place` | `node`, `service`, `database` or `certificate` | Where the console offers it |
| `name` | string | The rule name it suggests |
| `description` | string | What it catches |
| `severity` | `info`, `warning`, `major` or `critical` | The alarm severity it suggests |
| `subject` | string | The subject it watches. `{check}` is replaced with a health check name |
| `scope` | `servers`, `services`, `installations` or `certificates` | The kind of resource the rule watches |
| `spec` | object | The condition: `{trigger, mode, recovery}`, or `{conditions, …}` for a terminal template, as in the [rule body](/docs/reference/rest-api/#alerts) |

Durations below are in the units the API uses: milliseconds. `1 min` is
`60000`.

## Node templates

Scope `servers`. In the console: the node page, **Add alert**.

| ID | Name | Severity | Subject | Trigger | Mode | Recovery |
| --- | --- | --- | --- | --- | --- | --- |
| `node-offline` | Node offline | critical | `node.agent.status` | state in `offline` | sustained, `for_ms` `120000` | trigger no longer holds, hold `0` |
| `node-never-connected` | Node never connected | warning | `node.agent.status` | state in `pending` | sustained, `for_ms` `1800000` | trigger no longer holds, hold `0` |
| `node-cpu-high` | High CPU | warning | `node.cpu.percent` | `gt` `90` | window average, `window_ms` `600000`, `min_coverage_pct` `80` | `lt` `80`, hold `300000` |
| `node-cpu-spikes` | CPU spikes | warning | `node.cpu.percent` | `ge` `95` | repeated, `count` `5`, `window_ms` `1800000`, `min_spacing_ms` `60000` | trigger no longer met, hold `0` |
| `node-memory-pressure` | Memory pressure | major | `node.mem.used_percent` | `gt` `90` | sustained, `for_ms` `600000` | `lt` `85`, hold `0` |
| `node-disk-filling` | Disk filling up | warning | `node.disk.max_used_percent` | `gt` `85` | sustained, `for_ms` `300000` | trigger no longer holds, hold `0` |
| `node-disk-almost-full` | Disk almost full | critical | `node.disk.max_used_percent` | `gt` `95` | sustained, `for_ms` `120000` | trigger no longer holds, hold `0` |
| `node-swap-in-use` | Swap in use | warning | `node.swap.used_percent` | `gt` `50` | sustained, `for_ms` `600000` | trigger no longer holds, hold `0` |
| `node-load-high` | Load high | warning | `node.load.per_cpu` | `gt` `2` | sustained, `for_ms` `600000` | trigger no longer holds, hold `0` |
| `node-rebooted` | Node rebooted | info | `node.uptime.seconds` | `lt` `600` | immediate | trigger no longer holds (after 10 minutes of uptime), hold `0` |

:::note
`node.load.per_cpu` is unknown on Windows nodes, so `node-load-high` never
fires there. `node-rebooted` resolves by itself ten minutes after the boot.
:::

## Terminal templates

Scope `servers`. Each but the first three has one condition, `include_started` and `show_command`
off, and `quiet_minutes` `15`. See
[See and watch terminal commands](/docs/guides/watch-terminals/).

| ID | Name | Severity | Subject | Condition |
| --- | --- | --- | --- | --- |
| `remote-request` | Approval needed | warning | `terminal.request` | A command or shell waits for somebody's approval |
| `break-glass` | Break-glass used | critical | `terminal.break_glass` | Somebody went past the approvals. Open until somebody else reviewed it |
| `terminal-unrecorded` | Session not recorded | major | `terminal.unrecorded` | A session that should be recorded is not: the recording failed or reached its limit |
| `terminal-production` | Terminal in production | info | `terminal.open` | `environment` has the word `prod`, `production`, `prd` or `live` |
| `terminal-root` | Terminal as root | warning | `terminal.open` | `login` is `root` |
| `command-destructive` | Destructive command | major | `terminal.command` | `rm` with `-r`, `mkfs`, `wipefs`, `shred`, `blkdiscard`, `dd` to a device, `docker` `prune` or `rm` of volumes, images and containers, or `DROP DATABASE` or `DROP TABLE` |
| `command-stops-service` | Service stopped by hand | warning | `terminal.command` | `systemctl` or `service` stops or disables a unit, `docker` stops, kills or removes a container, or the node is restarted |
| `command-access` | Accounts or access changed | warning | `terminal.command` | Users, groups, passwords, `sudo` rules or `authorized_keys` |

`remote-request`, `break-glass` and `terminal-unrecorded` have no condition. Forge adds each of them
as a rule the first time a [rule for commands](/docs/guides/command-rules/)
needs it; disable the rule to hear nothing.

The patterns catch common forms, not every way to do the same thing.
`forge alerts templates` prints them in full.

## Service templates

Scope `services`, one series per instance (the service on one node).
In the console: the service's **Health Checks** tab, **Add alert**, or
**Alert when this fails** in a check's menu, which fills `{check}`.

| ID | Name | Severity | Subject | Trigger | Mode | Recovery |
| --- | --- | --- | --- | --- | --- | --- |
| `service-liveness-failing` | Liveness failing | critical | `health.liveness.{check}` | state in `failing` | sustained, `for_ms` `60000` | trigger no longer holds, hold `0` |
| `service-readiness-failing` | Readiness failing | major | `health.readiness.{check}` | state in `failing` | sustained, `for_ms` `60000` | trigger no longer holds, hold `0` |
| `service-startup-exhausted` | Startup failed | critical | `health.startup.{check}` | state in `exhausted` | immediate | trigger no longer holds, hold `0` |
| `service-health-flapping` | Health flapping | warning | `health.readiness.{check}` | state in `failing` | repeated, `count` `3`, `window_ms` `900000`, `min_spacing_ms` `0` | trigger no longer met, hold `0` |
| `service-instance-failed` | Instance failed | critical | `app.instance.state` | state in `failed`, `exited` | sustained, `for_ms` `60000` | trigger no longer holds, hold `0` |
| `service-deploy-failed` | Deployment failed | major | `app.deploy.status` | state in `failed` | immediate | trigger no longer holds, hold `0` |
| `service-stranded` | Service stranded | critical | `app.deploy.status` | state in `stranded` | immediate | trigger no longer holds, hold `0` |
| `service-tag-watch-failing` | Watched tag cannot be checked | major | `app.tag_watch.failures` | `ge` `3` | immediate | trigger no longer holds, hold `0` |

**Instance failed** waits 60 seconds. A container that Forge starts again within
that time raises no alarm; see
[services that end or are stopped](/docs/concepts/alerts/#services-that-end-or-are-stopped-on-purpose).

`app.instance.state` counts a systemd service that is `inactive` or
`not_found` as `failed` while Forge wants it running, for example after
`systemctl stop` on the node. One you stopped from Forge stays `inactive`.

`service-tag-watch-failing` has one series per service, not per instance:
the registry checks of a [watched image tag](/docs/guides/services/#redeploy-when-an-image-tag-moves)
that failed in a row. No redeploy happens until a check succeeds.

## Database templates

In the console: **Add alert** in a package's row menu, on the node's
**Packages** tab or the package page. Databases are package installations,
so these templates work for any package.

| ID | Name | Severity | Scope | Subject | Trigger | Mode | Recovery |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `database-stopped` | Database stopped | critical | `installations` | `package.state` | state in `stopped` | sustained, `for_ms` `120000` | trigger no longer holds, hold `0` |
| `database-operation-failed` | Install or upgrade failed | major | `installations` | `package.status` | state in `failed` | immediate | trigger no longer holds, hold `0` |
| `package-update-available` | Package update available | info | `installations` | `package.update` | state in `revision`, `patch`, `minor`, `major` | immediate | trigger no longer holds, hold `0` |
| `database-host-disk-filling` | Database host disk filling up | warning | `servers` | `node.disk.max_used_percent` | `gt` `85` | sustained, `for_ms` `300000` | trigger no longer holds, hold `0` |
| `database-host-memory-pressure` | Database host memory pressure | major | `servers` | `node.mem.used_percent` | `gt` `90` | sustained, `for_ms` `600000` | `lt` `85`, hold `0` |

`database-stopped` sees whether the package's service runs, also when someone
stops it on the node. It does not see a database that runs but refuses
connections, a package that has no service of its own, or one on a node that is
offline.

The two host templates watch the node the database runs on: started from a
package, they are scoped to that installation's node.

:::note
There is no "port not answering" template. Forge has no probe that tests a
database's own port yet; see the note under
[Subjects](/docs/concepts/alerts/#subjects).
:::

## Certificate templates

Scope `certificates`: uploaded ingress certificates, and those of Let's
Encrypt, one for each endpoint and edge. In the console: **Ingress** →
**Certificates**, **Alert** on a certificate. The id of a Let's Encrypt
certificate is `<site-id>@<node-id>`.

| ID | Name | Severity | Subject | Trigger | Mode | Recovery |
| --- | --- | --- | --- | --- | --- | --- |
| `certificate-expires-14d` | Certificate expires within 14 days | warning | `tls.cert.expires_in_days` | `lt` `14` | immediate | trigger no longer holds, hold `0` |
| `certificate-expires-3d` | Certificate expires within 3 days | critical | `tls.cert.expires_in_days` | `lt` `3` | immediate | trigger no longer holds, hold `0` |
| `certificate-problem` | Certificate not renewed or incomplete | major | `tls.cert.state` | state in `renewal-failed`, `incomplete` | immediate | trigger no longer holds, hold `0` |

Replacing the certificate with a renewed one resolves the alarm on the next
pass. Forge looks at Let's Encrypt certificates every 6 hours, and at each
apply and renewal.

## Example

The `node-cpu-high` template as the API returns it:

```json
{
  "id": "node-cpu-high",
  "place": "node",
  "name": "High CPU",
  "description": "CPU averages above 90 % over 10 minutes; clears below 80 % for 5 minutes.",
  "severity": "warning",
  "subject": "node.cpu.percent",
  "scope": "servers",
  "spec": {
    "trigger": { "kind": "threshold", "cmp": "gt", "value": 90.0 },
    "mode": { "mode": "window_average", "window_ms": 600000, "min_coverage_pct": 80 },
    "recovery": { "condition": { "kind": "threshold", "cmp": "lt", "value": 80.0 }, "hold_ms": 300000 }
  }
}
```

## Related

- [Alerts](/docs/concepts/alerts/): rules, series, time conditions and subjects
- [Create alerts from templates](/docs/guides/alert-templates/)
- [`forge alerts templates`](/docs/reference/cli/alerts/#forge-alerts-templates)
- [REST API: Alerts](/docs/reference/rest-api/#alerts)
