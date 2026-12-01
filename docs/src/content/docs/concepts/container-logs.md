---
title: Container log collection
description: How Forge collects the output of the services marked for it, the resource use of every Docker container on a node, and the log files services list, attributes it to services and stacks, and delivers it without loss.
sidebar:
  order: 14
---

Forge collects the resource use of every Docker container on a Linux node.
For the services you mark with **Collect output in Forge** (`collect_logs`),
it also collects their output: container stdout and stderr, the journald
output of native services, and the log files they list. This page explains what is
collected, how a line finds its service or stack, and how delivery stays
complete across restarts.

:::caution
Every line a container writes to stdout or stderr is stored in the
analytics database, including lines that contain tokens, passwords or
personal data. Keep secrets out of container output, or leave the service
unmarked (see [Choose which services are collected](#choose-which-services-are-collected)).
:::

## Choose which services are collected

Output is collected only for services marked **Collect output in Forge**
in the service editor (`collect_logs`, `--collect-logs true`). It is off
for every service by default. A node can run hundreds of services, and
most of them do not need their output in Forge.

The mark changes only what Forge collects. The service's own output stays
where it was: `docker logs` and `journalctl` work as before. Logs a service
sends itself, with an ingest key over Seq, OpenTelemetry or the other
formats, reach Forge whether or not it is marked; see
[Send and search service logs](/docs/guides/application-logs/).

The server sends each node the `forge.app` labels of the marked services
placed on it in every heartbeat answer, so marking or unmarking a service
takes effect within one heartbeat, without a deploy. A container adopted
as a service has no `forge.app` label until its first deploy, so the server
also sends its name, and its lines get the service's label. Other containers Forge did
not deploy, and compose containers without a `forge.app` label, have no
mark, so their output is not collected. Their resource use still is.

## What is collected

| What | Source | Stored in |
| --- | --- | --- |
| Every line on stdout and stderr of a marked service | Docker's log stream of each of its running containers | `app_logs`, `source = container` |
| Every journal entry of a marked native service | journald, for Forge's `forge-app-…` units and adopted units | `app_logs`, `source = journal` |
| Every new line of a file a marked service lists in `log_files` | The files themselves, polled every second, only inside the service's own folders | `app_logs`, `source = file` |
| CPU, memory (used and limit), network and block I/O rates, restarts | One sample per container and minute, for every container | `container_metrics_1m`, rolled up hourly into `container_metrics_1h` |

The root helper (`forge-agent-helper`) watches Docker's `/events` and
follows each container that starts. The agent fetches what the helper
collected on every heartbeat and writes it to its
[spool](/docs/concepts/analytics/#node-spools). The agent uploads the
spool straight to the analytics worker on port `3832`; the lines and
samples never pass through `forge-server`. Collection needs a running
analytics engine: while `[analytics] engine = "off"`, the server tells
nodes not to collect.

Windows nodes do not collect container telemetry.

```diagram
alt: Container telemetry flow
flow:
  rows:
    - steps:
        - { label: "Docker Engine", note: "/events, logs, stats" }
        - { label: "forge-agent-helper (root)", note: "follows containers, buffers, keeps cursors" }
        - { label: "forge-agent", note: "seals lines and samples into the spool" }
        - { label: "forge-analytics-worker", note: "mTLS :3832 · attributes from the client certificate" }
        - { label: "Analytics", note: "app_logs, container_metrics_1m / _1h", tone: accent }
```

## Attribution

The analytics worker decides who a line or sample belongs to. It takes the
node from the client certificate of the upload, never from a value in the
file. Then it
reads the container's labels in this order:

1. `forge.app = <environment>/<name>` names a service, but only a service
   placed on that node. A node cannot write into another node's services.
2. `forge.stack`, else `com.docker.compose.project`, names the stack.
3. Anything else is **unattributed**: it belongs to the node.

| Line belongs to | Who may read it |
| --- | --- |
| A service | `log.read` on the service (or its environment) |
| A stack | `view` on the node |
| Nothing (unattributed) | `view` on the node |

## Levels

Each line becomes a log event, read like this:

- A CLEF line (with `@t`, `@mt` or `@m`) is read as an ingested Seq event.
- Another JSON object gives its level from `@l`, `level`, `Level`, `lvl` or
  `severity`, and its message from `msg`, `message`, `Message` or `MESSAGE`.
  The other keys become properties.
- A logfmt line (`key=value` pairs with a `level`, `lvl` or `severity` key
  and at least one other key) gives its level from that key and its message
  from `msg` or `message`. The other keys become properties.
- Other plain text is the message, after Forge removes a known prefix. A
  leading date, time, or both is dropped, because Docker already gives the
  event its time, with a zone (`UTC`, `Z`, `+01:00`) after it. A level word
  after that sets the level. A sentence that starts with a lower-case word
  such as "error" keeps it.
- Without a level, a stderr line is `Warning` and a stdout line is
  `Information`.

Prefixes Forge reads:

| Logger output | Level | Message |
| --- | --- | --- |
| `2026-11-21T12:00:48Z ERROR boom` | `Error` | `boom` |
| `16:59:23 DEBUG cache miss` | `Debug` | `cache miss` |
| `[16:59:23 INF] Successful login` (Serilog console) | `Information` | `Successful login` |
| `[16:59:23 [Warning] Slow query` | `Warning` | `Slow query` |
| `[16:59:23 Genie.Api [Information] S3 ready` (Serilog with `{SourceContext}` before the level) | `Information` | `S3 ready` |
| `[2026-11-29 16:59:23.120 ERR] boom` | `Error` | `boom` |
| `INF\| started` | `Information` | `started` |
| `2026-11-29 16:59:23 \| WARN \| low disk` | `Warning` | `low disk` |
| `[WARN] retrying`, `error: no route` | `Warning`, `Error` | `retrying`, `no route` |
| `time=… level=error msg="db down" code=7` (logfmt) | `Error` | `db down`, with property `code` |
| `[1/3] building` | stream default | `[1/3] building` (a bracket without a time is left alone) |

When Forge removes a prefix, the event keeps the removed part in a
`prefix` property (`[16:59:23 INF]`, `2026-11-21T12:00:48Z ERROR`), so the
expanded row still shows what the container wrote without storing the
line twice. A logfmt line keeps its fields as properties and gets no
extra property.

## Multi-line events

Stack traces and other output span several lines. Forge joins a line into
the event before it when all of these hold:

- The line comes from the same container.
- It came within 2 seconds of that event.
- It looks like a continuation:
  - it is indented;
  - it starts with `at `, `---> `, `--- End of`, `Caused by:`,
    `Traceback (most recent call last)` or `goroutine `, or is a
    `... N more` line;
  - it names an exception the way .NET and Java print one after the message:
    a dotted type ending in `Exception` or `Error`, such as
    `System.NullReferenceException: Object reference not set …`. A bare
    `Error: …` line is not one.
- After a Python `Traceback` or a Go `goroutine` line, every following line
  without a time or level prefix joins too, such as Python's final
  `ValueError: …` and Go's frame names.
- The joined text stays within 32 KiB. Later lines become events of their
  own.

Where a joined line goes:

- Exception lines go to the event's `exception`: frames, inner exceptions,
  exception names, every line inside a traceback or goroutine dump, and every
  line after the exception started. So `Unhandled exception …` followed by
  `System.NullReferenceException: …` and its frames is one event, with the
  level of the first line.
- Other indented lines extend the message, for example a multi-line message
  or an ASCII-art banner a service prints at startup. They are not shown as
  an exception.

Joining happens within one upload from the node, so a trace split across
two uploads shows as two events. A blank line or a JSON object never joins.
A line left with no text at all, such as a blank line or a time and level
with nothing after them, is dropped when nothing joined it, so it doesn't
show as an empty row.

## Native service journals

A native service runs as a systemd unit, so its output goes to journald,
not Docker. While collection is on for the node, the root helper also
follows the journal of the marked native services deployed to it: Forge's own
`forge-app-…` units and units adopted as services. It reads the unit list
from the deployed service specs, checks it once a minute, and follows no
other unit, so `sshd`, `cron` and the rest of the system journal stay out
of Forge.

A unit that two deployed services claim (the same unit adopted in two
environments, or two services whose unit names collide) is followed for
neither, so one service never receives another's journal.

Each journal entry travels the container path: the same buffer, cursor,
spool row and attribution. The helper gives it the service's
`forge.app = <environment>/<name>` label, so it belongs to that service
when the service is placed on the node. The event has `source = journal`,
the unit name without `.service` in `container_name`, and no container id.

| Journal priority | Read as | Level without a prefix |
| --- | --- | --- |
| 0–4 (emergency to warning) | `stderr` | `Warning` |
| 5–7 (notice, info, debug) | `stdout` | `Information` |

The text is read like a container line (see [Levels](#levels) and
[Multi-line events](#multi-line-events)), so a level prefix, a JSON line or
logfmt wins over the priority.

Positions survive restarts of the helper, the agent and the server, as for
containers. With no stored position, the helper starts at the current end
of the journal, so entries written before collection started are not
imported. A unit that joins later, such as a newly adopted one, is read
from the oldest position stored for the other units.
The `exclude` list matches containers only; to stop journal collection for
one service, unmark it. Journal collection needs `journalctl` on
the node and does not run on Windows.

## Service log files

Some apps write their log only to files. A service, native or container,
can list those files in `log_files`, and while the service is marked the helper
tails them. It reads the list from the deployed service specs, as for
journals, and follows only files whose resolved path is inside the
service's folder `/srv/forge/apps/<environment>/<service>` or the host
side of one of its bind mounts. A link out of those folders is ignored, so
a service cannot use the list to read the rest of the host; see
[Security model: service log files](/docs/concepts/security-model/#service-log-files).

Polling, not file-change notifications, keeps the helper free of an extra
dependency and behaves the same on every filesystem; the cost is one
`stat` per file per second. Each line takes the container path with the
service's `forge.app` label, so it is attributed like a container line. The
event has `source = file`, the path in a `file` property, and no container
id or name. Its text is read like a container line (see [Levels](#levels)
and [Multi-line events](#multi-line-events)), and its time is when the
helper read it.

Rotation is followed by inode and size. A new file under the same name
(logrotate's `create`) or a file that got shorter (`copytruncate`) is read
again from the top, and a file that appears after the first scan is read
from its start. The first scan starts at the end of each existing file, so
history is not imported.

File positions differ from container cursors in one way: the helper saves
them every 15 seconds in its state folder, not when the agent acknowledges
a batch. A helper crash can therefore repeat or skip up to that window of
lines. File tailing does not run on Windows. For every limit, see
[Log ingest formats: log files](/docs/reference/log-ingest-formats/#log-files).

## Other ways to send

Native services can also send structured logs with an ingest key, and
syslog or GELF to the node's receivers. See
[Log ingest formats](/docs/reference/log-ingest-formats/).

## Delivery

Delivery is at least once:

- The helper keeps one batch pending until the agent acknowledges it. The
  agent acknowledges a batch only after it has sealed the lines into a
  spool file on disk.
- Only an acknowledged batch moves the container's cursor (a Docker
  timestamp). The cursor lives in the helper's root-only state folder.
- The spool file is deleted only after the worker has stored it and named
  it in its answer. The worker remembers the files it stored, so a file
  sent again is not stored twice.
- A restart of the helper, the agent, the worker or the server neither
  drops nor repeats stored lines. A failure of the worker in the middle of
  storing one file stores part of it twice when the agent resends it.

The helper buffers at most 20,000 lines or 16 MiB. When the buffer is full
it drops the oldest lines and reports how many. A batch holds at most
2,000 lines of up to 16 KiB each. The spool then caps what waits on disk
(512 MiB by default, oldest file dropped first); see
[Node spools](/docs/concepts/analytics/#node-spools).

:::note
Agents of the previous release do not spool. They send container lines
and samples in heartbeats, and the server acknowledges them with
`container_logs_ack` once stored, as before.
:::

## Retention

Container lines share `app_logs` with ingested service logs, so they follow
`[analytics.retention] app_logs_days`. Container samples follow the node
history retentions: per-minute rows `node_metrics_days`, hourly rows
`node_rollup_days`. See [Analytics](/docs/concepts/analytics/) and the
[configuration reference](/docs/reference/configuration/).

## Turn collection off

Collection is on by default for every node, for the services marked for
it. A node setting changes it,
on the node's **Details** tab as **Collect container logs and metrics** or through the
API: `enabled` turns it off, for container output, native service
journals and service log files alike, and `exclude` leaves containers out by name or by a
`key=value` label (at most 64 entries). The server sends the setting back in
every heartbeat answer, so a change takes effect within one heartbeat.
Changing it needs `server.manage` on the node and is audited as
`server.container_telemetry.update`. See
[`PUT /servers/{id}/container-telemetry`](/docs/reference/rest-api/#container-telemetry).

## Trust boundaries

The helper reads Docker as root, but the request that drives it is a closed,
unsigned helper operation, `container_telemetry`: it only reads, and its
settings can only make collection smaller. Everything it reads goes to Forge
through the agent anyway. See
[`forge-agent-helper`](/docs/reference/cli/forge-agent-helper/).

## Related

- [Send and search service logs](/docs/guides/application-logs/)
- [REST API: Service logs](/docs/reference/rest-api/#service-logs)
- [Agent protocol](/docs/reference/agent-protocol/)
- [Spool file format](/docs/reference/spool-file-format/)
