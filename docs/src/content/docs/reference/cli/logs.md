---
title: forge logs
description: Search the structured logs services send, the container output, journals and log files nodes collect and the syslog and GELF messages they receive, follow new events, count values, export to a file and purge stored events, from the command line.
sidebar:
  order: 7.5
---

`forge logs` searches the log events in Forge's analytics database: events
that services send with an ingest key, the container output, native
service journals and service log files that nodes collect, and the syslog and GELF messages that
nodes receive. It uses [`GET /api/v1/logs`](/docs/reference/rest-api/#service-logs),
the same endpoint as the **Logs** page. For the task, see
[Send and search service logs](/docs/guides/application-logs/); for how
container lines are read, see [Container log collection](/docs/concepts/container-logs/).
Every command takes the [global flags](/docs/reference/cli/#global-flags).

To manage the ingest keys that services send with, use
[`forge services log-keys`](/docs/reference/cli/services/#forge-services-log-keys-list).

## Permissions

| What you read | Cedar action | Scope | MFA |
| --- | --- | --- | --- |
| Events of a service named in `--service` | `log.read` | the service (or its environment) | no |
| Without `--service`: every service you may read | `log.read` | each service | no |
| Container lines that belong to no service | `view` | the node | no |
| `purge --service`: delete one service's events | `log.manage` | the service | yes |
| `purge` without `--service`: delete every stored event | `analytics.configure` | the platform | yes |

`log.read` is in the `platform_admin`, `workspace_admin`, `operator`,
`developer`, `dba` and `auditor` roles. A `--service` you cannot read exits
with `6`. `log.manage` is in `platform_admin`, `workspace_admin`, `operator`
and `developer`; `analytics.configure` is in `platform_admin`. See the [Cedar schema](/docs/reference/cedar-schema/).

The server must run an analytics engine (`[analytics] engine` is not
`off`); otherwise the command exits with `9` (`503 analytics_off`).

## Commands

| Command | What it does |
| --- | --- |
| [`forge logs`](#forge-logs) | Prints one page of matching events, oldest first, and with `--follow` keeps printing new ones. Also counts values (`--top`) and saves events to a file (`--export`) |
| [`forge logs purge`](#forge-logs-purge) | Deletes stored events of one service or of the whole store, all of them or those before a time |

### forge logs

Prints the newest `--limit` events that match the filters, oldest at the
top. Filters combine with AND; repeated `--service` or `--node` values
combine with OR. Needs `log.read` on each service it shows.

**Synopsis**

```text
forge logs [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--service`, `-s <SERVICE>` | service name or id, repeatable | every service you may read | no | Only events of these services, whichever node sent them. A name must match exactly one service you can see; pass `--environment` when it does not. At most 200 | `-s api -s worker` |
| `--environment <ENVIRONMENT>` | environment id or name | none | no | The environment the `--service` names are looked up in | `--environment shop-prod` |
| `--node <NODE>` | node id, host name or display name, repeatable | every node | no | Only events from these nodes | `--node lab-b` |
| `--level <LEVELS>` | comma-separated level names | every level | no | Only these levels: `Verbose`, `Debug`, `Information`, `Warning`, `Error`, `Fatal`, or a short form such as `warn`, `err`, `ftl` | `--level error,fatal` |
| `--query`, `-q <QUERY>` | string | none | no | Words to find in message and exception, and conditions on properties, combined with `AND`, `OR`, `NOT` and brackets (at most 4000 characters). The language is in [Search the logs](/docs/guides/application-logs/#search-the-logs). A date without an offset is in your machine's time zone | `-q "Customer = 'acme' AND timeout"` |
| `--container <CONTAINER>` | string, at most 256 characters | none | no | Container lines of this container: its name, or a prefix of its id | `--container web-1` |
| `--stack <STACK>` | string, at most 256 characters | none | no | Lines of this stack: `<environment>/<stack>`, or a Compose project name | `--stack shop-prod/orders` |
| `--source <SOURCE>` | `ingest`, `container`, `journal`, `file`, `syslog` or `gelf` | every source | no | `ingest`: sent by services with an ingest key. `container`: collected from Docker. `journal`: the journald output of native services, collected by the node. `file`: lines of the log files a service lists, tailed by the node. `syslog`, `gelf`: received by the node's syslog and GELF receivers | `--source journal` |
| `--from <FROM>` | duration back from now (`90s`, `15m`, `2h`, `7d`), RFC 3339 with an offset, or epoch ms | none | no | Window start, on the event time. The seconds of a date are optional | `--from 2026-11-20T15:00Z` |
| `--to <TO>` | the same as `--from` | now | no | Window end | `--to 15m` |
| `--limit <N>` | integer | `100`, `10` or `100000` | no | Events per page, 1 to 500. With `--top`, how many values, 1 to 100. With `--export`, how many events, up to 100000. Values outside the range are clamped | `--limit 500` |
| `--follow`, `-f` | flag | off | no | After the first page, ask for newer events every 2 seconds and print them until you press Ctrl+C | `-f` |
| `--top <NAME>` | property or built-in name | none | no | Instead of events, print the most frequent values of this name and how many events have each. Counts every event the other flags select. Not with `--follow` or `--export` | `--top Customer` |
| `--export <FILE>` | path ending in `.csv` or `.ndjson`, or `-` | none | no | Save every matching event, newest first, to a new file that only you can read. `-` writes JSON lines to stdout. Not with `--follow` | `--export errors.csv` |

A duration in `--from` or `--to` counts back from your machine's clock. When the
administrator set a maximum search lookback, an older `--from` is moved
forward to that limit without an error.

**Examples**

```sh
# The last 100 events of one service
forge logs -s api --environment shop-prod

# Errors and fatal events of the last two hours on one node
forge logs -s api --node lab-b --level error,fatal --from 2h

# Events with a property value and a word in the message
forge logs -s api -q "Customer = 'acme' AND timeout"

# Slow or failed requests since a date, without the health checks
forge logs -s api -q "(StatusCode >= 500 OR ElapsedMs > 1000) AND NOT Path LIKE '/health%' AND @Timestamp >= '2026-10-16'"

# The customers with the most failed requests today
forge logs -s api -q "StatusCode >= 500 AND @Timestamp > now() - 1d" --top Customer

# Every error of the last week, for a spreadsheet
forge logs --level error,fatal --from 7d --export errors.csv

# Output of one container, followed live
forge logs --source container --container web-1 -f

# Syslog messages of the last 15 minutes from one node
forge logs --source syslog --node lab-b --from 15m

# The newest 500 events of a stack, as JSON
forge -o json logs --stack shop-prod/orders --limit 500 > orders-logs.json
```

**Output**

```text
$ forge logs -s api --environment shop-prod --limit 3
TIME                     LEVEL        SERVICE  NODE   MESSAGE
2026-11-29 10:02:11 UTC  Information  api      lab-b  Order 1042 placed
2026-11-29 10:02:12 UTC  Warning      api      lab-b  Slow query on orders (812 ms)
2026-11-29 10:02:14 UTC  Error        api      lab-c  Payment provider timed out
```

Times are local, with the zone after them (` UTC` or an offset such as
` +01:00`). With `--follow`, new events print one per line without the
header: time, level, `service @ node` (the container name for a line
without a service), then the message. With no matching events the table
prints `no rows`.

With `-o json`, `result` is the list of [event objects](/docs/reference/rest-api/#event-object),
oldest first, with every field: properties, exception, trace ids,
`environment_id`, container and stream. With `--follow`, each poll that
finds new events prints one more JSON document.

`--top` prints a table, and below it on stderr how many values and events
there are:

```text
$ forge logs -s api -q "StatusCode >= 500" --top Customer
COUNT  VALUE
41     Acme GmbH
7      Globex
2 different values in 48 events; 3 events have none.
```

With `-o json`, `result` is the answer of
[`GET /api/v1/logs/values`](/docs/reference/rest-api/#service-logs).
`--export` prints the file's name, format, rows and size. It writes to
`<file>.forge-part` first and renames it when it is complete. The columns
are in the [REST API](/docs/reference/rest-api/#get-logsexport).

Exit codes: `0` success; `2` an invalid `--from`, `--to`, `--level`,
`--source`, `--query` or `--top`, an export file with another extension, or an ambiguous service name; `3` not signed in;
`4` no `log.read`; `6` no such service or node, or one you cannot read; `7`
the export file exists; `9`
analytics is off, busy or unreachable (`503`).

**See also**: [`forge services log-keys`](/docs/reference/cli/services/#forge-services-log-keys-list),
[`forge services logs`](/docs/reference/cli/services/#forge-services-logs) (one
instance's journal or Docker log, read live from the node),
[Send and search service logs](/docs/guides/application-logs/).

### forge logs purge

Deletes stored log events (`POST /api/v1/logs/purge`): one service's
events with `--service`, or every stored event, node and container lines
included, with `--all`. Pass exactly one of the two. With `--before`, only
events whose event time is earlier. It cannot be undone. Before it runs, it asks
you to type the service as you gave it in `--service`, or the word `purge`
with `--all`; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)). The audit log is never touched. Works on DuckDB
and ClickHouse.

With `--service`, it needs `log.manage` on the service; with `--all`,
`analytics.configure` on the platform. Both need an MFA-verified session;
the command asks for your code when it needs one, or run
[`forge auth step-up`](/docs/reference/cli/auth/) first. Audited
as `logs.purge` with the service, `before` and the number deleted.

**Synopsis**

```text
forge logs purge [OPTIONS] <--service <SERVICE>|--all>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--service <SERVICE>` | service name or id | none | one of `--service` and `--all` | Only this service's events. A name must match exactly one service you can see | `--service api` |
| `--all` | flag | off | one of `--service` and `--all` | Every stored event, of all services and nodes | `--all` |
| `--environment <ENVIRONMENT>` | environment id or name | none | no | The environment the `--service` name is looked up in | `--environment shop-prod` |
| `--before <TIME>` | RFC 3339, epoch ms, or a duration back from now (`90s`, `15m`, `12h`, `7d`) | none (whatever their time) | no | Only events before this time. A duration counts back from your machine's clock | `--before 7d` |

**Examples**

```sh
# Delete one service's events older than a week; type `api` when asked
forge logs purge --service api --environment shop-prod --before 7d

# Delete one service's events before a fixed time
forge logs purge --service api --before 2026-11-01T00:00:00Z

# Delete every stored event; type `purge` when asked
forge logs purge --all
```

**Output**

```text
$ forge logs purge --service api --environment shop-prod --before 7d
Delete the log events of api before 2026-11-25 10:02:11 UTC (https://forge.example.test)? This cannot be undone.
Type `api` to confirm: api
Deleted 1832 log events.
```

The prompt names the server you are signed in to. In an interactive
session without MFA, the command asks for your code first and then
retries. With `-o json`,
`result` is `{"deleted": <n>}` and the `Deleted` line is not printed:

```json
{
  "result": { "deleted": 1832 },
  "schema": "forge.cli/v1"
}
```

On DuckDB, the day files stay and their space is reused by later writes;
empty ones go with the retention.

Exit codes: `0` success; `1` the text you typed did not match
(`cancelled`); `2` neither or both of `--service` and `--all`, an invalid
`--before`, an ambiguous service name, or no terminal to confirm on
(`confirmation_needs_terminal`); `3` not signed in; `4` no `log.manage` or `analytics.configure`;
`5` an MFA-verified session is required (`step_up_required`); `6` no such
service; `9` analytics is off, busy or unreachable (`503`).

**See also**: [`forge logs`](#forge-logs),
[Analytics settings](/docs/guides/analytics-settings/) (retention).
