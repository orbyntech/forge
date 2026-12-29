---
title: Log ingest formats
description: Every path, port, header, encoding, answer and field mapping of the log formats Forge accepts (Seq, OTLP/HTTP, JSON lines, Loki push, Elasticsearch bulk, syslog and GELF) and of the native service journals and service log files nodes collect.
sidebar:
  order: 12
---

This page lists the log ingest formats Forge accepts, how it authenticates
them, what it answers and how it maps each format's fields onto a log event.
The five HTTP formats carry an ingest key. Syslog and GELF arrive on
receivers on each node, carry no key and are attributed by the service name
they give. To set up a service, see
[Send and search service logs](/docs/guides/application-logs/).

## Where to send

Every format is served in two places, on the same paths:

| Listener | Base URL | Who sends |
| --- | --- | --- |
| The node's local log listener | `http://127.0.0.1:5341` for systemd services, `http://forge-node:5341` for containers and compose stack services (`FORGE_LOG_URL`) | Services Forge runs on that node. Linux nodes; on Windows the listener binds loopback only |
| `forge-server` | The server's base URL, for example `https://<forge-server>` | Apps outside the fleet |

| Format | Method and path | Body |
| --- | --- | --- |
| Seq | `POST /api/events/raw` (also `?clef`) | CLEF lines, or a `{"Events":[…]}` document. See [Ingest body](/docs/reference/rest-api/#ingest-body) |
| OpenTelemetry logs | `POST /v1/logs` | OTLP/HTTP `ExportLogsServiceRequest`, protobuf or JSON encoding |
| JSON lines | `POST /api/ingest/ndjson` | One JSON object per line |
| Loki push | `POST /loki/api/v1/push` | The JSON form of a Loki push request |
| Elasticsearch bulk | `POST /_bulk` or `POST /<index>/_bulk` | `_bulk` action and document lines. `<index>` is letters, digits, `-`, `_` and `.`, at most 255 characters |

None of these paths is under `/api/v1`. Any other path answers `404`; any
method other than `POST` answers `405` on the node listener.

Syslog and GELF are not HTTP. Each node receives them on its own ports, and
`forge-server` does not accept them:

| Format | Node port | Transport | Section |
| --- | --- | --- | --- |
| Syslog (RFC 5424 and RFC 3164) | `5514` | UDP and TCP | [Syslog](#syslog-node-receiver) |
| GELF | `12201` | UDP and TCP | [GELF](#gelf-node-receiver) |

## Encodings

| Header | Accepted values | Otherwise |
| --- | --- | --- |
| `Content-Type` | `application/x-protobuf` on `/v1/logs` only (OTLP/HTTP protobuf, the OpenTelemetry default). Any other value, or none, is read as UTF-8 JSON text | Protobuf on any other path answers `415` |
| `Content-Encoding` | none, `identity` or `gzip` | Any other encoding (`br`, `deflate`, `snappy`, …) answers `415`. Read on every path, on the server and the node listener |

- **OTLP over gRPC is not supported.** Forge serves no gRPC endpoint (port
  `4317`). Use the HTTP exporter (`http/protobuf` or `http/json`).
- **Loki's protobuf body** (snappy-compressed protobuf, the default of
  Promtail and Grafana Alloy) is not supported and answers `415`.

The node turns a gzip or protobuf body into JSON text before it writes the
body to its spool, so the spool and the analytics worker only ever see JSON.

## Authentication

Every request carries a service's ingest key (`flk_…`) in one of these
headers. When a request carries more than one, the first in this order wins:

| Header | Example | Used by |
| --- | --- | --- |
| `X-Seq-ApiKey` | `X-Seq-ApiKey: flk_…` | Seq clients (Serilog, `seqlog`, `pino-seq`) |
| `X-Forge-Log-Key` | `X-Forge-Log-Key: flk_…` | Any client that sets a custom header |
| `Authorization` | `Authorization: Bearer flk_…` (`bearer` also accepted) | OpenTelemetry exporters (`OTEL_EXPORTER_OTLP_HEADERS`), Vector |

The key decides the service. An event cannot name another service. Basic
authentication and `Authorization: ApiKey …` are not read.

The node listener accepts only keys of services placed on that node. It
learns new and revoked keys with its next heartbeat.

## Answers

| Format | Node listener | `forge-server` |
| --- | --- | --- |
| Seq | `201` `{"MinimumLevelAccepted":null}` | `201` `{"MinimumLevelAccepted":null}` |
| OpenTelemetry logs | `200` `{}` | `200` `{}` |
| JSON lines | `201` `{"MinimumLevelAccepted":null}` | `201` `{"accepted":<n>}`, the number of events stored |
| Loki push | `204`, no body | `204`, no body |
| Elasticsearch bulk | `200` `{"took":0,"errors":false,"items":[…]}` | `200`, same body |

The Elasticsearch answer holds one item per action line, in order:
`{"index":{"status":201}}` or `{"create":{"status":201}}` for an `index` or
`create` action, and status `200` for `delete` and `update`, which Forge
skips. `errors` is always `false`.

The node listener answers once the body is in its spool. It undoes gzip and
protobuf, but it does not parse the events: a malformed body is skipped later, when the analytics worker
stores the spool file. `forge-server` passes the body to the worker, which
parses and stores it before the server answers, and refuses a malformed body
with `400`.

Errors are the same for every format. See
the errors table under
[Service logs](/docs/reference/rest-api/#service-logs) in the REST API
reference for the server, and the troubleshooting table in
[Send and search service logs](/docs/guides/application-logs/#troubleshooting)
for the node listener.

## Limits

All formats share the limits of Seq ingest:

| Limit | Value |
| --- | --- |
| Events per request | 10,000. More answers `400` |
| Body, node listener | `[analytics.listener] max_body_kb`, default 1 MiB, both as sent and after gzip is undone. Larger answers `413` |
| Body, `forge-server` | 16 MiB as sent, and 16 MiB after gzip is undone. Larger answers `413` (`too_large`) |
| Rate, node listener | `[analytics.listener] rate_per_sec`, default 50 requests a second per key, on the Docker bridge address only. Over the rate answers `429` |
| Message, template, exception | 32 KiB each; longer text is cut and ends in `…` |
| Properties | When the property bag is over 32 KiB, values longer than 1 KiB are cut to 1 KiB |

Retention, the node spool and the analytics queue apply as for Seq ingest.
See [Configuration: `[analytics.listener]`](/docs/reference/configuration/#analyticslistener).

## Levels

Every format ends in one of six levels. A level name is matched in any case
against the names in the [level table](/docs/reference/rest-api/#ingest-body)
(`warn`, `WARNING`, `err`, `critical`, …). A missing or unknown level is
`Information`. A name that is more than a spelling of one of the six, such as
`Notice` or `Audit`, [is kept](/docs/guides/application-logs/#levels-of-your-own).

| Level | OTLP `severityNumber` | pino number |
| --- | --- | --- |
| `Verbose` | 1–4 | 10 |
| `Debug` | 5–8 | 20 |
| `Information` | 9–12 | 30 |
| `Warning` | 13–16 | 40 |
| `Error` | 17–20 | 50 |
| `Fatal` | 21–24 | 60 |

## OpenTelemetry logs (`/v1/logs`)

The body is an `ExportLogsServiceRequest`, in protobuf
(`Content-Type: application/x-protobuf`) or in the
[OTLP/JSON encoding](https://opentelemetry.io/docs/specs/otlp/#json-protobuf-encoding)
(`application/json`). Both encodings map the same way. Every
`resourceLogs[].scopeLogs[].logRecords[]` entry becomes one event. A body
that is not such a request answers `400`.

| Event field | Comes from |
| --- | --- |
| Time | `timeUnixNano`; when it is missing or `0`, `observedTimeUnixNano`; otherwise the ingest time. A string or a number of nanoseconds |
| Level | `severityNumber` (table above); when it is missing or outside 1–24, `severityText` |
| Message | `body`. A string body is the message; any other body (a map, a list, a number) is stored as JSON text |
| Properties | The resource's `attributes`, then the record's `attributes`. A record attribute wins over a resource attribute of the same name. Integer values sent as strings become numbers |
| `otel.scope` property | `scopeLogs[].scope.name`, when it is not empty |
| Exception | The attributes `exception.type`, `exception.message` and `exception.stacktrace`, joined as `<type>: <message>` and the stack trace on the next line. They are removed from the properties |
| Trace and span | `traceId` and `spanId` as lower-case hex (protobuf bytes are written as hex). Empty and all-zero ids are dropped |

A `service.name` resource attribute is kept as a property; it does not pick
the service.

Example JSON body:

```json
{
  "resourceLogs": [{
    "resource": { "attributes": [
      { "key": "service.name", "value": { "stringValue": "api" } }
    ] },
    "scopeLogs": [{
      "scope": { "name": "orders" },
      "logRecords": [{
        "timeUnixNano": "1767323045678000000",
        "severityNumber": 13,
        "severityText": "WARN",
        "body": { "stringValue": "Disk /var at 91%" },
        "attributes": [
          { "key": "mount", "value": { "stringValue": "/var" } },
          { "key": "percent", "value": { "intValue": "91" } }
        ],
        "traceId": "5b8efff798038103d269b633813fc60c",
        "spanId": "eee19b7ec3c1b174"
      }]
    }]
  }]
}
```

## JSON lines (`/api/ingest/ndjson`)

One JSON object per line, the shape structured loggers such as pino, Go's
`slog`, zap and structlog write. Empty lines are skipped. A line that is not
a JSON object fails the request (`400 line N is not a JSON object` on the
server).

For each event field Forge takes the first key present, in this order, and
removes it from the properties:

| Event field | Keys, in order | Accepted values |
| --- | --- | --- |
| Time | `ts`, `time`, `timestamp`, `@timestamp`, `t` | RFC 3339 text, or an epoch number: below 10,000,000,000 it is seconds (fractions allowed), otherwise milliseconds |
| Level | `level`, `lvl`, `severity`, `loglevel`, `log.level` | A level name, a pino number (10–60) or an OTLP severity number (1–24) |
| Message | `msg`, `message`, `text` | Text; any other value is stored as JSON text |
| Exception | `exception`, `error`, `err`, `stack`, `error.stack_trace`, `error.message` | Text; an object (such as pino's `err`) is stored as JSON text |
| Trace id | `trace_id`, `traceId`, `trace.id` | Text |
| Span id | `span_id`, `spanId`, `span.id` | Text |
| Properties | Every other key | As sent |

Dotted keys are read as written: `{"log.level":"warn"}` is the level, but a
nested `{"log":{"level":"warn"}}` is a property in this format.

Example body:

```json
{"time":"2026-01-02T03:04:05.678Z","level":"WARN","msg":"Disk almost full","mount":"/var","percent":91}
{"time":1767323046000,"level":50,"msg":"Payment failed","err":{"type":"TimeoutError","message":"gateway timed out"},"trace_id":"5b8efff798038103d269b633813fc60c"}
```

## Loki push (`/loki/api/v1/push`)

The body is the JSON form of a Loki push request:

```json
{
  "streams": [{
    "stream": { "app": "api", "level": "warning" },
    "values": [
      ["1767323045678000000", "Disk /var at 91%"],
      ["1767323046000000000", "level=error msg=\"payment failed\" order=1042", { "trace_id": "5b8efff798038103d269b633813fc60c" }]
    ]
  }]
}
```

Each entry of `values` is one event:

| Event field | Comes from |
| --- | --- |
| Time | The first element, nanoseconds since the epoch as a string; otherwise the ingest time |
| Level | A stream label `level`, `detected_level` or `severity`, in that order. Without one, the level prefix of the line itself, read the same way as [container output](/docs/concepts/container-logs/) (logfmt, a JSON line, or a time and level prefix) |
| Message | The line, without the time and level prefix that was read. A logfmt or JSON line gives its `msg`, and its other fields become properties. When a prefix was removed, the whole line is kept in the `raw` property |
| Properties | The fields read from the line, then the stream labels, then the third element (structured metadata). A later one wins over an earlier one of the same name |

Loki's default protobuf body (snappy-compressed), which Promtail and Grafana
Alloy send, is not supported and answers `415`. A Loki push carries no
exception and no trace or span field.

## Elasticsearch bulk (`/_bulk`, `/<index>/_bulk`)

The body is an
[Elasticsearch `_bulk` request](https://www.elastic.co/docs/api/doc/elasticsearch/operation/operation-bulk):
action lines, each followed by a document line.

| Action | What Forge does |
| --- | --- |
| `index`, `create` | Stores the next line as one event |
| `delete` | Skipped. It has no document line |
| `update` | Skipped, with its document line |

The document is read like a JSON line (see above), with these additions:

- Nested ECS objects are read too: `log.level`, `error.message`,
  `error.stack_trace`, `trace.id` and `span.id` count whether they are sent
  as dotted keys or as nested objects (`{"log":{"level":"warn"}}`).
- The action's `_index` is kept in the `es.index` property. Other action
  metadata (`_id`, `_type`) is ignored.

So an ECS document maps as follows: `@timestamp` is the time, `log.level`
the level, `message` the message, `error.stack_trace` (else `error.message`)
the exception, and `trace.id` and `span.id` the trace and span.

Example body:

```json
{"create":{"_index":"logs-api"}}
{"@timestamp":"2026-01-02T03:04:05.678Z","log":{"level":"warn"},"message":"Disk almost full","host":{"name":"lab-a"}}
```

Forge does not answer `GET /` or any other Elasticsearch API. Clients that
check the cluster before they send, such as Filebeat and Logstash's
`elasticsearch` output, do not work. Vector works with its health check off
and `api_version` set. Fluent Bit's `es` output authenticates with Basic or
`ApiKey`, which Forge does not read; use Fluent Bit's `http` output to the
JSON-lines path instead. See
[Send and search service logs](/docs/guides/application-logs/#log-shippers).

## Node receivers

The node receives syslog and GELF without an ingest key (decision D-188 in
`DECISIONS.md`).

| Property | Value |
| --- | --- |
| Addresses | The log listener's addresses only: `127.0.0.1`, the Docker bridge gateway (containers reach it as `forge-node`) and the node's extra listen address. Never a wildcard address |
| Platforms | Linux. Windows nodes bind `127.0.0.1` only |
| Runs when | The server has an analytics engine. With `[analytics] engine = "off"` nodes run no receivers |
| Longest message | 64 KiB. A longer TCP frame is cut to 64 KiB; the rest of the frame is skipped |
| TCP connections | At most 64 open across both receivers; another is closed at once. A connection idle for 5 minutes is closed |
| Queue | 10,000 messages wait for the spool writer. When the queue is full, or the spool is full or below its free-disk floor, a message is dropped and counted as refused in the node's spool status |
| Answer | None. UDP has no answer, and TCP gets no reply |
| Encoding | UTF-8. A message that is not valid UTF-8 is dropped |

:::note
The server sends no extra listen address, so the receivers listen on
loopback and the bridge gateway only. Devices elsewhere on the network
cannot reach them. To collect from them, run a relay on the node, such as
rsyslog listening on `514` and forwarding to `127.0.0.1:5514`.
:::

Each message is written to the spool as received, with an empty key and
the format `syslog` or `gelf` (see
[Spool file format](/docs/reference/spool-file-format/#log)). The analytics
worker parses it and picks its service.

### Service by name

The message names its sender. The worker matches that name against the
services placed on the node that received it:

| Format | Name comes from |
| --- | --- |
| Syslog RFC 5424 | `APP-NAME` |
| Syslog RFC 3164 | `TAG`, without a `[pid]` suffix |
| GELF | `_service`, else `_forge.app`, else `_forge_app` |

| The name is | The event belongs to |
| --- | --- |
| `<environment>/<name>` of a service placed on the node, exactly | That service |
| A bare `<name>` that only one service on the node has | That service |
| A bare name two or more services on the node have, any other name, or none | The node. It is read like an unattributed container line: you need `view` on the node |

Only services placed on the receiving node match, so a message cannot reach
a service on another node.

:::caution
The receivers check no credential. Anything that can reach them can write
events into any service on that node by naming it: local processes and,
through the bridge gateway, containers, including another service's
containers. Use an ingest key and an HTTP format when attribution must be
trusted. See [Security model: syslog and GELF receivers](/docs/concepts/security-model/#syslog-and-gelf-receivers).
:::

### Syslog (node receiver)

Port `5514` on UDP and TCP, not `514`, because the agent does not run as
root. One UDP datagram is one message. On TCP each message is framed one of
two ways, chosen per message:

- **Octet counting** (RFC 6587): the length in bytes, a space, then the
  message, for example `16 <13>api: two two`. A length over 64 KiB, or
  more than 10 digits without the space, closes the connection.
- **Newline**: the message ends at a line feed, or at a NUL byte (what
  Python's `SysLogHandler` sends over TCP).

A message that started must arrive whole within 30 seconds, and a
connection idle for 5 minutes is closed, so a slow sender can't hold one of
the 64 connection slots.

A message starts with `<PRI>`, a number from 0 to 191. A message without a
valid `<PRI>` is skipped. After it comes either format:

| Format | Shape |
| --- | --- |
| RFC 5424 | `<PRI>1 TIMESTAMP HOSTNAME APP-NAME PROCID MSGID [STRUCTURED-DATA] MSG`. `-` means empty |
| RFC 3164 | `<PRI>Mmm dd hh:mm:ss HOSTNAME TAG[pid]: MSG`. The time and host may be missing, as in `<13>api: hello` from `logger` over a local socket |

| Event field | Comes from |
| --- | --- |
| Time | RFC 5424 `TIMESTAMP`, when it is within 24 hours of the node's receive time; otherwise the receive time, and the message's own time is kept in the `claimed_time` property (epoch ms), so a keyless sender can't backdate events. RFC 3164 has no year, so the node's receive time is used. Without a time, the receive time |
| Level | The severity, `PRI % 8`: 0–2 `Fatal`, 3 `Error`, 4 `Warning`, 5–6 `Information`, 7 `Debug` |
| Message | `MSG`, without a leading UTF-8 byte order mark |
| `syslog.facility` property | The facility, `PRI / 8`, as a number |
| `syslog.procid` property | RFC 5424 `PROCID`, or the RFC 3164 `[pid]` |
| `syslog.msgid` property | RFC 5424 `MSGID` |
| `sd.<id>.<param>` properties | Each RFC 5424 structured-data parameter, for example `sd.meta.seq` from `[meta seq="1"]`. Escaped `\"`, `\]` and `\\` are undone |
| `host` property | `HOSTNAME` |
| Service | `APP-NAME` or `TAG`, see [Service by name](#service-by-name) |

Example RFC 5424 message:

```text
<165>1 2026-01-02T03:04:05.678Z lab-a prod/api 812 ID47 [meta seq="1"] Order 7 placed
```

This is an `Information` event of the service `prod/api` with the
properties `syslog.facility` `20`, `syslog.procid` `812`, `syslog.msgid`
`ID47`, `sd.meta.seq` `1` and `host` `lab-a`.

### GELF (node receiver)

Port `12201` on UDP and TCP.

| Transport | Framing | Compression |
| --- | --- | --- |
| UDP | One datagram is one message, or one chunk of it. Chunks (`1e 0f`, an 8-byte message id, the chunk number and the count) are reassembled. All chunks of a message must arrive within 5 seconds, a message has at most 128 chunks and 64 KiB in all; otherwise it is dropped. At most 1,000 messages and 8 MiB are held for reassembly at once per address; chunks past that are dropped. A plain datagram over 64 KiB is dropped | None, gzip or zlib, detected from the first bytes |
| TCP | Each message ends with a NUL byte. A message that started must arrive whole within 30 seconds, and a connection idle for 5 minutes is closed | None. TCP messages must be uncompressed |

The message is a JSON object. Anything else is skipped.

| Event field | Comes from |
| --- | --- |
| Time | `timestamp`, seconds since the epoch with a fraction, when within 24 hours of the node's receive time; otherwise the receive time, with the message's own time in `claimed_time`. Missing: the node's receive time |
| Level | `level`, a syslog severity, mapped as for syslog. Missing: `Information` |
| Message | `short_message` |
| Exception | `full_message`, unless it equals `short_message` |
| Properties | Each additional field `_x` as property `x`, and `host` and any other field as sent. `version`, `_id` and the field that named the service are dropped |
| Service | `_service`, `_forge.app` or `_forge_app`, see [Service by name](#service-by-name) |

Example message:

```json
{"version":"1.1","host":"lab-a","short_message":"Payment failed","full_message":"Payment failed\n  at Gateway.Charge()","timestamp":1767323045.678,"level":3,"_service":"prod/api","_order":1042}
```

This is an `Error` event of `prod/api` with the stack trace as its
exception and the properties `host` and `order`.

Docker's `gelf` log driver adds the container's labels you list in
`labels` as `_<label>` fields. Containers Forge deploys carry the label
`forge.app=<environment>/<name>`, so `--log-opt labels=forge.app` makes the
driver send `_forge.app`, which names the service.

## Native service journals

Nodes also collect the journald output of the native (systemd) services
deployed to them. This needs no format and no key. The root helper follows
the journal of Forge's `forge-app-…` units and of adopted units, and of no
other unit.

| Event field | Comes from |
| --- | --- |
| Source | `journal` |
| Service | The service the unit belongs to |
| `container_name` | The unit name without `.service`, for example `forge-app-prod-api` |
| `stream` | `stderr` for journal priority 0–4, `stdout` for 5–7 |
| Time | The entry's `__REALTIME_TIMESTAMP` |
| Level, message, exception | `MESSAGE`, read like a container line: a level prefix, JSON or logfmt wins; otherwise `Warning` for priority 0–4 and `Information` for 5–7. Stack traces are joined the same way |

See [Container log collection: native service journals](/docs/concepts/container-logs/#native-service-journals).

## Log files

Nodes tail the log files a service lists in `log_files`. This needs no
format and no key. To set it up, see
[Collect log files](/docs/guides/application-logs/#collect-log-files).

### Patterns

| Rule | Value |
| --- | --- |
| Form | An absolute path, for example `/srv/forge/apps/prod/api/logs/*.log` |
| Wildcards | `*` (any run of characters) and `?` (one character), in the file name only. `[` is refused anywhere |
| `..` | Refused as a path component |
| Length | At most 512 characters per pattern |
| Count | At most 16 patterns per service |
| Refused pattern | `400` on `POST` or `PUT /services/{id}`: `` log file `<pattern>`: an absolute path, wildcards (* ?) only in the file name, no `..` ``, or `log files: at most 16 patterns` |

### Which files are read

The root helper (`forge-agent-helper`) reads the deployed service specs in
`/etc/forge/apps` and expands each pattern. It reads a match only when its
resolved path is a regular file with a single link inside one of the
service's roots:

- the service's folder, `/srv/forge/apps/<environment>/<service>`;
- the host side of each of the service's bind mounts.

Each read opens the file without following any link: it is resolved
beneath its root with `openat2` (no symlinks, no magic links), checked to be
a regular file with one link (a hard link to a file elsewhere is refused),
and only then opened for reading. FIFOs and devices are never opened. This
needs Linux 5.6 or later; on older kernels log files are not read and the
helper logs a warning once.

A match outside these roots, including a link that leads outside them, is
ignored without an error. A container service lists host paths, not paths
inside the container.

### Reading

| Behaviour | Value |
| --- | --- |
| Poll | Every second; no inotify |
| Pattern expansion | Every 15 seconds: new files and rotated files are picked up then |
| Files per node | At most 256, across all services |
| Read per file per poll | At most 1 MiB; the rest is read on the next polls |
| Line length | A line over 64 KiB is cut and sent |
| First scan | Starts at the current end of every file that exists, so older lines are not imported |
| A file that appears later | Read from its start |
| New inode (logrotate `create`) or a shorter file (`copytruncate`) | Read again from the top |
| Positions | Device, inode and offset per file, saved every 15 seconds in the helper's root-only state folder (`file-positions.json`). A restart resumes from them; a crash can repeat or skip up to 15 seconds of lines |
| Collection switch | **Collect container logs and metrics** on the node's **Details** tab, shared with container output and journals |
| Platforms | Linux nodes. Windows nodes do not tail files |

A deploy of a service that lists files fails on a node whose agent does not
report the `log_files` fact, with
`this node's agent is too old to tail log files; update the agent first`.
Windows agents never report it.

### Event fields

| Event field | Comes from |
| --- | --- |
| Source | `file` |
| Service | The service that lists the file, when it is placed on the node |
| `file` property | The file's resolved path, for example `/srv/forge/apps/prod/api/logs/app.log` |
| `container_id`, `container_name` | `null` |
| `stream` | `stdout` |
| Time | When the helper read the line. A CLEF line's `@t` wins. A date or time in a text prefix is removed and kept in the `prefix` property, not used as the event time, so lines from a backlog carry the time they were read |
| Level, message, exception | The line, read like a container line: a level prefix, JSON or logfmt sets the level, otherwise `Information`. Stack traces are joined per file the same way |

See [Container log collection: levels](/docs/concepts/container-logs/#levels)
and [Multi-line events](/docs/concepts/container-logs/#multi-line-events).

## Node attribution

An event sent to a node's listener or receivers, or collected from its
containers, journals or log files, is attributed to that node. An event
sent to `forge-server` is attributed to a node when one of its properties
`MachineName`, `Node`, `Host`, `HostName` or `hostname` names a node the
service is placed on. See
[Node of an event](/docs/reference/rest-api/#event-object).

## Related

- [REST API: service logs](/docs/reference/rest-api/#service-logs)
- [Spool file format](/docs/reference/spool-file-format/): how the node
  keeps each request until it uploads it.
- [Analytics: how service logs are stored](/docs/concepts/analytics/#how-service-logs-are-stored)
