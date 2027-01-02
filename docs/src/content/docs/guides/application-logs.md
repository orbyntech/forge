---
title: Send and search service logs
description: Give a service a log ingest key, send structured logs with Seq, OpenTelemetry (OTLP/HTTP, protobuf or JSON), JSON lines, Loki push or Elasticsearch bulk from .NET, Node.js, Python, Go, Java or a log shipper, send syslog or GELF to the node, have the node tail a service's log files, and search them in the Logs console.
sidebar:
  order: 25
---

This guide shows you how to send structured logs from your services to Forge
and read them in the **Logs** console. Forge accepts the Seq ingestion
protocol, OpenTelemetry logs over OTLP/HTTP (protobuf or JSON), JSON lines, Loki push
(JSON) and Elasticsearch bulk requests, so many loggers and log shippers
write to Forge without code changes. Each node also receives syslog and
GELF, for daemons and drivers that cannot send a key, and tails the log
files a service lists, for apps that only write files.

A service that Forge runs on a node sends its logs to a listener on that
node. The node keeps them in its spool and uploads them to the analytics
worker. An app outside the fleet sends them to the Forge server. For how
this works, see [Analytics: node spools](/docs/concepts/analytics/#node-spools).

:::note
To have nodes collect a service's output with no change to the app, tick
**Collect output in Forge** in the service editor (or
`forge services update <service> --collect-logs true --yes`). Nodes then
collect its container output or its systemd journal and attribute it to
the service. It is off by default. An app that writes only to files also
lists them: see [Collect log files](#collect-log-files). Send
structured logs when you want levels, properties and exceptions that plain
output does not carry. See
[Container log collection](/docs/concepts/container-logs/#native-service-journals).
:::

## Before you begin

- The server has an analytics database (`[analytics] engine` is `embedded`
  or `clickhouse`). See [Choose and connect databases](/docs/guides/databases/).
  With analytics off, the **Logs** page says
  **Log analytics is not available**, nodes run no log listener, and the
  server answers `503`.
- To create or revoke ingest keys you need `log.manage` on the service:
  `platform_admin`, `workspace_admin`, `operator` or `developer`.
- To reveal a key again later you need `secret.read` on the service's
  environment (`platform_admin` or `workspace_admin`) and an MFA-verified
  session.
- To set the service's environment variables you need `deploy` on its
  environment.
- To read logs you need `log.read` on the service: the roles above, plus
  `dba` and `auditor`. The **Viewer** role (`customer`) cannot read logs.
- The service exists in Forge. See [Services](/docs/guides/services/).
- For a service on a node: the node reaches the control plane on TCP
  `3832` (the analytics worker). See [Network ports](/docs/reference/network-ports/).
  Systemd and container services are supported on Linux nodes.
- For an app outside the fleet: the machine reaches the Forge server over
  HTTPS.
- Syslog and GELF need no key and no permission to send; skip to
  [Send syslog or GELF](#send-syslog-or-gelf). They reach only the node
  itself: senders on the node and its containers.
- Log files need no key; skip to [Collect log files](#collect-log-files).
  Setting the list needs `deploy` on the service's environment. Only Linux
  nodes tail files.

## Steps

### 1. Create an ingest key

To let Forge make and inject the key for a container or systemd service
instead, skip to step 2 and use **Inject a log key**.

1. Open the service's page.
2. In the **Log ingest keys** panel, select **New key** (or **Create a key**
   when the service has none).
3. Enter a **Name** that says where the key is used, for example
   `production`. It is 1 to 80 characters.
4. Select **Create key**.
5. Copy the key. It starts with `flk_`.

:::caution
Anyone with the key can write events to this service, and to no other.
Keep it in your secret store and pass it to the service as an environment
variable, not in source code.
:::

Forge keeps the token sealed. If you lose it, an administrator can show it
again: select the eye button next to the key in **Log ingest keys** (the
token shows for 30 seconds), or run
`forge services log-keys reveal <key-id>`. This needs `secret.read` and an
MFA-verified session, is refused with an API key, and is audited as
`service.log_key.reveal`. Keys created before Forge kept tokens sealed
cannot be revealed: create a new key, switch the service to it, and revoke
the old one.

From the command line, create the key and keep the token in a variable. The
CLI prints the bare token on its own line, so you can pipe it straight into
your secret store:

```sh
forge services log-keys create <service> --environment <environment> --name production
```

```text
flk_<token>
```

List a service's keys to see which ones are in use. Tokens are never shown
in the list:

```sh
forge services log-keys list <service> --environment <environment>
```

```text
ID        NAME        PREFIX      CREATED                  LAST USED
<key-id>  production  flk_3f9a1c  2026-12-22 09:12:40 UTC  2026-12-22 10:02:11 UTC
```

`forge services log-keys revoke <key-id>` asks you to type the key id;
`--yes` cannot skip it. Deleting the service deletes its keys too. See
[`forge services log-keys`](/docs/reference/cli/services/#forge-services-log-keys-create).

![A service page's Log ingest keys panel with one active key](../../../assets/screenshots/application-logs-ingest-keys.webp)

![The New key dialog for a log ingest key](../../../assets/screenshots/application-logs-new-key.webp)

### 2. Give the key and the URL to the service

**A service Forge runs on a node.** Forge already sets these variables in
the service's environment:

| Variable | Value | Read by |
| --- | --- | --- |
| `FORGE_LOG_URL` | The node listener: `http://127.0.0.1:5341` for systemd services, `http://forge-node:5341` for containers and compose stack services | Seq clients and your own code |
| `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` | `FORGE_LOG_URL` plus `/v1/logs` | OpenTelemetry SDKs |
| `OTEL_EXPORTER_OTLP_LOGS_PROTOCOL` | `http/protobuf` | OpenTelemetry SDKs |

How each runtime reaches the listener:

| Runtime | Listener address |
| --- | --- |
| Systemd (and Forge's supervisor) | `127.0.0.1:5341` |
| Container | `forge-node:5341`. Forge adds `--add-host forge-node:host-gateway`, so `forge-node` is the node's Docker bridge address |
| Compose stack service | `forge-node:5341`, with `forge-node:host-gateway` in `extra_hosts`. With `network_mode: host`, `127.0.0.1:5341` and no host entry. A service with `network_mode: service:<name>` or `container:<name>` gets only the variables; `network_mode: none` gets neither |

If you set one of these variables on the service yourself, your value wins.
In a compose stack, set it under the service's `environment`; a value in an
`env_file` is overridden by the one Forge adds. A `forge-node` entry you
put in `extra_hosts` is kept.

Then give the service its key, in one of two ways.

**Let Forge inject a key** (container and systemd services, not compose
stacks):

1. On the service's page, open **Environment variables**.
2. Tick **Inject a log key**.
3. Save and deploy the service.

At each deploy Forge adds `FORGE_LOG_KEY=<key>` and
`OTEL_EXPORTER_OTLP_HEADERS=Authorization=Bearer%20<key>`, so Seq clients and
OpenTelemetry SDKs need no further setup. The key appears in **Log ingest
keys** as `managed by Forge` with a **managed** badge. To rotate it, revoke
it: the next deploy makes a new one. From the command line, run
`forge services update <service> --inject-log-key true --yes`, then deploy.

:::note
The injected key sits in the service's environment file on its nodes (mode
`0600`) and in the environment of its processes. A variable of the same name
that you set yourself wins over the injected one.
:::

**Add the key yourself**, with the key from step 1:

1. On the service's page, open **Environment variables**.
2. Add `FORGE_LOG_KEY` with the key as its value. Forge marks it as a
   secret because the name ends in `_KEY`.
3. For OpenTelemetry, also add `OTEL_EXPORTER_OTLP_HEADERS` with the value
   `Authorization=Bearer%20<token>`, and mark it as a secret. SDKs decode
   `%20` to a space; a plain space works in most SDKs too.
4. Save and deploy the service.

The node accepts a key only for services placed on that node. Forge sends it
a new key at once, which takes a second or two while the node is connected.

**An app outside the fleet.** Use the Forge server's base URL, for example
`https://<forge-server>`, and pass the key in the same variables:

```sh
export FORGE_LOG_URL='https://<forge-server>'
export FORGE_LOG_KEY='<token>'
# For OpenTelemetry SDKs
export OTEL_EXPORTER_OTLP_LOGS_ENDPOINT='https://<forge-server>/v1/logs'
export OTEL_EXPORTER_OTLP_LOGS_PROTOCOL='http/protobuf'
export OTEL_EXPORTER_OTLP_HEADERS="Authorization=Bearer%20$FORGE_LOG_KEY"
```

### 3. Configure your logger

Forge accepts five formats on the same listener. Pick the one that suits
your stack:

| Your stack | Use |
| --- | --- |
| .NET | [OpenTelemetry](#opentelemetry) with the HTTP exporter (`HttpProtobuf`), or [Seq](#seq-protocol) with Serilog |
| Node.js | [OpenTelemetry](#opentelemetry), [Seq](#seq-protocol) with `pino-seq`, or [JSON lines](#json-lines) from pino |
| Python | [OpenTelemetry](#opentelemetry) (`opentelemetry-exporter-otlp-proto-http`), [Seq](#seq-protocol) with `seqlog`, or [JSON lines](#json-lines) from `logging` |
| Go | [OpenTelemetry](#opentelemetry) (`otlploghttp` with the `slog` bridge), or [JSON lines](#json-lines) from `log/slog` |
| Java | [OpenTelemetry](#opentelemetry) with the Java agent, or a [log shipper](#log-shippers) |
| Fluent Bit, Vector, OpenTelemetry Collector | [Log shippers](#log-shippers) |

Send batches, not one request per event. The node's listener answers `429`
while its spool is full or, for containers, when a key sends more than 50
requests a second, and `413` for a body over 1 MiB (also once gzip is
undone). The exact field mapping and accepted encodings of every format are
in [Log ingest formats](/docs/reference/log-ingest-formats/).

#### OpenTelemetry

Forge accepts OTLP/HTTP logs at `/v1/logs`, in protobuf (the SDK default)
or JSON, uncompressed or gzip. With the variables from step 2, the SDK
needs no endpoint or key in code: it reads
`OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` and `OTEL_EXPORTER_OTLP_HEADERS`.

:::caution
OTLP over gRPC is not supported. Use your SDK's HTTP exporter, as in the
examples below. Some SDKs, such as .NET's, default to gRPC unless you choose
HTTP.
:::

:::note
Forge sets the logs variables only. An auto-instrumentation agent (Java,
Python `opentelemetry-instrument`, Node.js `@opentelemetry/sdk-node`) also
exports traces and metrics to its default endpoint and logs failures when
nothing listens there. Set `OTEL_TRACES_EXPORTER=none` and
`OTEL_METRICS_EXPORTER=none` on the service unless you run a collector for
them.
:::

**.NET.** Use the OpenTelemetry exporter with `HttpProtobuf`:

```sh
dotnet add package OpenTelemetry.Extensions.Hosting
dotnet add package OpenTelemetry.Exporter.OpenTelemetryProtocol
```

```csharp
using OpenTelemetry.Exporter;
using OpenTelemetry.Logs;
using OpenTelemetry.Resources;

var builder = WebApplication.CreateBuilder(args);

builder.Logging.AddOpenTelemetry(logging =>
{
    logging.SetResourceBuilder(ResourceBuilder.CreateDefault().AddService("api"));
    logging.IncludeFormattedMessage = true;
    logging.IncludeScopes = true;

    // The .NET exporter defaults to gRPC, which Forge does not serve.
    // It reads the key from OTEL_EXPORTER_OTLP_HEADERS.
    logging.AddOtlpExporter(otlp =>
    {
        otlp.Protocol = OtlpExportProtocol.HttpProtobuf;
        otlp.Endpoint = new Uri(Environment.GetEnvironmentVariable("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT")
            ?? "https://<forge-server>/v1/logs");
    });
});

var app = builder.Build();
app.Logger.LogWarning("Disk {Mount} at {Percent}%", "/var", 91);
app.Run();
```

With Serilog, `Serilog.Sinks.OpenTelemetry` works the same way. Set the
protocol and the full endpoint:

```csharp
using Serilog;
using Serilog.Sinks.OpenTelemetry;

Log.Logger = new LoggerConfiguration()
    .WriteTo.OpenTelemetry(o =>
    {
        o.Endpoint = Environment.GetEnvironmentVariable("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT")
            ?? "https://<forge-server>/v1/logs";
        o.Protocol = OtlpProtocol.HttpProtobuf;
        o.Headers = new Dictionary<string, string>
        {
            ["Authorization"] = $"Bearer {Environment.GetEnvironmentVariable("FORGE_LOG_KEY")}",
        };
        o.ResourceAttributes = new Dictionary<string, object> { ["service.name"] = "api" };
    })
    .CreateLogger();

Log.Warning("Disk {Mount} at {Percent}%", "/var", 91);
```

**Python.** Use `opentelemetry-exporter-otlp-proto-http`, not the `-grpc`
package:

```sh
pip install opentelemetry-sdk opentelemetry-exporter-otlp-proto-http
```

```python
import logging

from opentelemetry._logs import set_logger_provider
from opentelemetry.exporter.otlp.proto.http._log_exporter import OTLPLogExporter
from opentelemetry.sdk._logs import LoggerProvider, LoggingHandler
from opentelemetry.sdk._logs.export import BatchLogRecordProcessor
from opentelemetry.sdk.resources import Resource

# The exporter reads OTEL_EXPORTER_OTLP_LOGS_ENDPOINT and OTEL_EXPORTER_OTLP_HEADERS.
provider = LoggerProvider(resource=Resource.create({"service.name": "api"}))
provider.add_log_record_processor(BatchLogRecordProcessor(OTLPLogExporter()))
set_logger_provider(provider)

logging.basicConfig(level=logging.INFO)
logging.getLogger().addHandler(LoggingHandler(logger_provider=provider))

logging.warning("Disk almost full", extra={"mount": "/var", "percent": 91})
```

The provider flushes its batch when the program exits. `extra` fields
become properties.

**Go.** Use `otlploghttp` with the `log/slog` bridge:

```sh
go get go.opentelemetry.io/otel/exporters/otlp/otlplog/otlploghttp go.opentelemetry.io/otel/sdk/log go.opentelemetry.io/contrib/bridges/otelslog
```

```go
package main

import (
	"context"
	"log"

	"go.opentelemetry.io/contrib/bridges/otelslog"
	"go.opentelemetry.io/otel/exporters/otlp/otlplog/otlploghttp"
	sdklog "go.opentelemetry.io/otel/sdk/log"
)

func main() {
	ctx := context.Background()

	// Reads OTEL_EXPORTER_OTLP_LOGS_ENDPOINT and OTEL_EXPORTER_OTLP_HEADERS.
	exp, err := otlploghttp.New(ctx)
	if err != nil {
		log.Fatal(err)
	}

	provider := sdklog.NewLoggerProvider(sdklog.WithProcessor(sdklog.NewBatchProcessor(exp)))
	defer provider.Shutdown(ctx)

	logger := otelslog.NewLogger("api", otelslog.WithLoggerProvider(provider))
	logger.Warn("disk almost full", "mount", "/var", "percent", 91)
}
```

Set `OTEL_SERVICE_NAME` on the service to name it in the resource.

**Java.** Run the OpenTelemetry Java agent. It captures Logback, Log4j and
`java.util.logging` without code changes, and its default protocol is
`http/protobuf`:

```sh
curl -sSLo opentelemetry-javaagent.jar \
  https://github.com/open-telemetry/opentelemetry-java-instrumentation/releases/latest/download/opentelemetry-javaagent.jar
java -javaagent:./opentelemetry-javaagent.jar -jar app.jar
```

Set `OTEL_SERVICE_NAME`, `OTEL_TRACES_EXPORTER=none` and
`OTEL_METRICS_EXPORTER=none` on the service. The agent reads the logs
endpoint, protocol and key from the variables in step 2.

**Node.js.** Both `@opentelemetry/exporter-logs-otlp-proto` (protobuf) and
`@opentelemetry/exporter-logs-otlp-http` (JSON) work. The example is for
`@opentelemetry/sdk-logs` 0.200 or later:

```sh
npm install @opentelemetry/api-logs @opentelemetry/sdk-logs @opentelemetry/exporter-logs-otlp-proto @opentelemetry/resources
```

```js
const { logs, SeverityNumber } = require("@opentelemetry/api-logs");
const { LoggerProvider, BatchLogRecordProcessor } = require("@opentelemetry/sdk-logs");
const { OTLPLogExporter } = require("@opentelemetry/exporter-logs-otlp-proto");
const { resourceFromAttributes } = require("@opentelemetry/resources");

// The exporter reads OTEL_EXPORTER_OTLP_LOGS_ENDPOINT and OTEL_EXPORTER_OTLP_HEADERS.
const provider = new LoggerProvider({
  resource: resourceFromAttributes({ "service.name": "api" }),
  processors: [new BatchLogRecordProcessor(new OTLPLogExporter())],
});
logs.setGlobalLoggerProvider(provider);
process.on("SIGTERM", () => provider.shutdown().finally(() => process.exit(0)));

const logger = logs.getLogger("orders");
logger.emit({
  severityNumber: SeverityNumber.WARN,
  severityText: "WARN",
  body: "Disk almost full",
  attributes: { mount: "/var", percent: 91 },
});
```

**Any language (curl, JSON encoding).**

```sh
curl -sS -X POST "${FORGE_LOG_URL:-https://<forge-server>}/v1/logs" \
  -H "Authorization: Bearer $FORGE_LOG_KEY" \
  -H "Content-Type: application/json" \
  --data-binary @- <<'JSON'
{"resourceLogs":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"api"}}]},"scopeLogs":[{"scope":{"name":"orders"},"logRecords":[{"severityNumber":13,"body":{"stringValue":"Disk almost full"},"attributes":[{"key":"mount","value":{"stringValue":"/var"}}]}]}]}]}
JSON
```

An accepted request answers `200` with `{}`.

#### Seq protocol

Point the client at `FORGE_LOG_URL`. Do not add a path: Seq clients add
`/api/events/raw` themselves. The examples fall back to the server URL so
the same code runs off the fleet.

**.NET (Serilog).** Install `Serilog.Sinks.Seq` and add the sink:

```csharp
using Serilog;

var url = Environment.GetEnvironmentVariable("FORGE_LOG_URL") ?? "https://<forge-server>";

Log.Logger = new LoggerConfiguration()
    .Enrich.FromLogContext()
    .WriteTo.Seq(url,
        apiKey: Environment.GetEnvironmentVariable("FORGE_LOG_KEY"))
    .CreateLogger();

Log.Information("Order {OrderId} placed by {Customer}", 1042, "acme");
```

The sink batches events and retries a refused batch. To keep events on
disk while the target is unreachable, pass
`bufferBaseFilename: "logs/forge-buffer"` to `WriteTo.Seq`.

**Python (`seqlog`).**

```sh
pip install seqlog
```

```python
import logging
import os

import seqlog

seqlog.log_to_seq(
    server_url=os.environ.get("FORGE_LOG_URL", "https://<forge-server>") + "/",
    api_key=os.environ["FORGE_LOG_KEY"],
    level=logging.INFO,
    batch_size=50,
    auto_flush_timeout=5,
    override_root_logger=True,
)

logging.info("Order {OrderId} placed by {Customer}", OrderId=1042, Customer="acme")
```

**Node.js (`pino-seq` or `seq-logging`).**

```sh
npm install pino pino-seq
```

```js
const pino = require("pino");
const pinoSeq = require("pino-seq");

const stream = pinoSeq.createStream({
  serverUrl: process.env.FORGE_LOG_URL || "https://<forge-server>",
  apiKey: process.env.FORGE_LOG_KEY,
});
const log = pino({ level: "info" }, stream);

log.info({ OrderId: 1042, Customer: "acme" }, "Order placed");
```

With `seq-logging` directly, pass the same `serverUrl` and `apiKey` to
`new Logger({ serverUrl, apiKey, onError: console.error })`.

**Any language (CLEF over HTTP).** Send newline-delimited JSON in the
Compact Log Event Format (CLEF):

```sh
curl -sS -X POST "${FORGE_LOG_URL:-https://<forge-server>}/api/events/raw?clef" \
  -H "X-Seq-ApiKey: $FORGE_LOG_KEY" \
  -H "Content-Type: application/vnd.serilog.clef" \
  --data-binary @- <<'JSON'
{"@t":"2026-01-02T03:04:05.678Z","@l":"Warning","@mt":"Disk {Mount} at {Percent}%","Mount":"/var","Percent":91}
{"@t":"2026-01-02T03:04:06.000Z","@mt":"Job {JobId} done","JobId":"j-17"}
JSON
```

An accepted batch answers `201` with `{"MinimumLevelAccepted":null}`.

#### JSON lines

Post one JSON object per line to `/api/ingest/ndjson`. Forge reads the
time from `ts`, `time`, `timestamp` or `@timestamp`, the level from
`level`, `lvl` or `severity`, the message from `msg`, `message` or `text`,
and keeps every other field as a property. The examples batch lines and
post them once a second. A batch that fails is reported on stderr and
dropped; add a retry if you cannot lose events.

**Node.js (pino).** Node.js 18 or later, for `fetch`:

```js
const pino = require("pino");

const url = (process.env.FORGE_LOG_URL || "https://<forge-server>") + "/api/ingest/ndjson";
let lines = [];

async function flush() {
  if (lines.length === 0) return;
  const body = lines.join("");
  lines = [];
  try {
    const res = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/x-ndjson", "X-Forge-Log-Key": process.env.FORGE_LOG_KEY },
      body,
    });
    if (!res.ok) console.error(`forge log upload: ${res.status}`);
  } catch (e) {
    console.error(`forge log upload: ${e.message}`);
  }
}
setInterval(flush, 1000).unref();
process.on("beforeExit", flush);

// pino writes one JSON line per event: level 10-60, time in epoch ms, msg.
const log = pino({ level: "info" }, { write: (line) => lines.push(line) });

log.warn({ mount: "/var", percent: 91 }, "Disk almost full");
```

pino's `hostname` field lets Forge match events sent to the server URL to
a node.

**Python (`logging`).** Standard library only:

```python
import json
import logging
import os
import sys
import threading
import urllib.request


class ForgeHandler(logging.Handler):
    """Batches records as JSON lines and posts them to Forge every second."""

    def __init__(self, url, key):
        super().__init__()
        self.url = url.rstrip("/") + "/api/ingest/ndjson"
        self.key = key
        self.lines = []
        self.stop = threading.Event()
        threading.Thread(target=self._loop, daemon=True).start()

    def emit(self, record):
        event = {"ts": record.created, "level": record.levelname, "msg": record.getMessage(), "logger": record.name}
        event.update(getattr(record, "props", {}))

        if record.exc_info:
            event["exception"] = logging.Formatter().formatException(record.exc_info)

        with self.lock:
            self.lines.append(json.dumps(event, default=str))

    def flush(self):
        with self.lock:
            lines, self.lines = self.lines, []

        if not lines:
            return

        req = urllib.request.Request(
            self.url,
            data="\n".join(lines).encode(),
            method="POST",
            headers={"Content-Type": "application/x-ndjson", "X-Forge-Log-Key": self.key},
        )
        try:
            urllib.request.urlopen(req, timeout=10).close()
        except OSError as e:
            print(f"forge log upload: {e}", file=sys.stderr)

    def _loop(self):
        while not self.stop.wait(1):
            self.flush()


logging.basicConfig(level=logging.INFO)
logging.getLogger().addHandler(
    ForgeHandler(os.environ.get("FORGE_LOG_URL", "https://<forge-server>"), os.environ["FORGE_LOG_KEY"])
)

logging.warning("Disk almost full", extra={"props": {"mount": "/var", "percent": 91}})
```

`logging` flushes the handler when the program exits. Python level names
(`WARNING`, `CRITICAL`) map to Forge's levels.

**Go (`log/slog`).** Go 1.21 or later:

```go
package main

import (
	"bytes"
	"log/slog"
	"net/http"
	"os"
	"sync"
	"time"
)

// forgeWriter collects slog's JSON lines and posts them to Forge.
type forgeWriter struct {
	mu  sync.Mutex
	buf bytes.Buffer
	url string
	key string
}

func (w *forgeWriter) Write(p []byte) (int, error) {
	w.mu.Lock()
	defer w.mu.Unlock()

	return w.buf.Write(p)
}

func (w *forgeWriter) flush() {
	w.mu.Lock()
	body := bytes.Clone(w.buf.Bytes())
	w.buf.Reset()
	w.mu.Unlock()

	if len(body) == 0 {
		return
	}

	req, err := http.NewRequest(http.MethodPost, w.url+"/api/ingest/ndjson", bytes.NewReader(body))
	if err != nil {
		os.Stderr.WriteString("forge log upload: " + err.Error() + "\n")
		return
	}

	req.Header.Set("Content-Type", "application/x-ndjson")
	req.Header.Set("X-Forge-Log-Key", w.key)

	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		os.Stderr.WriteString("forge log upload: " + err.Error() + "\n")
		return
	}
	resp.Body.Close()
}

func main() {
	url := os.Getenv("FORGE_LOG_URL")
	if url == "" {
		url = "https://<forge-server>"
	}

	w := &forgeWriter{url: url, key: os.Getenv("FORGE_LOG_KEY")}
	go func() {
		for range time.Tick(time.Second) {
			w.flush()
		}
	}()
	defer w.flush()

	// slog writes {"time":"…","level":"WARN","msg":"…",…} per event.
	log := slog.New(slog.NewJSONHandler(w, nil))
	log.Warn("disk almost full", "mount", "/var", "percent", 91)
}
```

**Any language (curl).**

```sh
curl -sS -X POST "${FORGE_LOG_URL:-https://<forge-server>}/api/ingest/ndjson" \
  -H "X-Forge-Log-Key: $FORGE_LOG_KEY" \
  -H "Content-Type: application/x-ndjson" \
  --data-binary @- <<'JSON'
{"time":"2026-01-02T03:04:05.678Z","level":"warn","msg":"Disk almost full","mount":"/var"}
{"time":1767323046000,"level":"error","msg":"Payment failed","error":"gateway timed out","order":1042}
JSON
```

The node listener answers `201` with `{"MinimumLevelAccepted":null}`; the
server answers `201` with `{"accepted":2}`.

#### Log shippers

Run the shipper as a service of its own, or next to your app, and give it
the ingest key of the service whose logs it forwards. Every event a key
sends belongs to that key's service, so run one shipper output per service.
On a node, the key must belong to a service placed on that node.

**Fluent Bit.** Use the `http` output with JSON lines. Fluent Bit's `es`
output authenticates with Basic or `ApiKey`, which Forge does not read.

```ini
[INPUT]
    Name   tail
    Path   /var/log/<app>/*.json
    Parser json

[OUTPUT]
    Name             http
    Match            *
    Host             127.0.0.1
    Port             5341
    URI              /api/ingest/ndjson
    Format           json_lines
    Json_date_key    ts
    Json_date_format iso8601
    Header           X-Forge-Log-Key ${FORGE_LOG_KEY}
```

`ts` is the time Fluent Bit gives the record; it wins over a `time` field
in your line. For an app outside the fleet, set `Host` to the Forge server,
`Port` to `443` and add `tls On`.

**Vector.** The `http` sink with newline-delimited JSON:

```toml
[sinks.forge]
type = "http"
inputs = ["app_logs"]
uri = "http://127.0.0.1:5341/api/ingest/ndjson"
method = "post"
encoding.codec = "json"
framing.method = "newline_delimited"
request.headers.X-Forge-Log-Key = "${FORGE_LOG_KEY}"
```

Vector's `elasticsearch` and `loki` sinks also work. Forge answers no
health check or version request, so turn the health check off and set the
API version. The `loki` sink sends protobuf with its default `compression = "snappy"`, which Forge does not read; set `compression = "none"` or `"gzip"` to send JSON:

```toml
[sinks.forge_es]
type = "elasticsearch"
inputs = ["app_logs"]
endpoints = ["http://127.0.0.1:5341"]
api_version = "v8"
mode = "bulk"
bulk.index = "app"
healthcheck.enabled = false
request.headers.X-Forge-Log-Key = "${FORGE_LOG_KEY}"

[sinks.forge_loki]
type = "loki"
inputs = ["app_logs"]
endpoint = "http://127.0.0.1:5341"
encoding.codec = "json"
compression = "none"
labels.app = "api"
healthcheck.enabled = false
request.headers.X-Forge-Log-Key = "${FORGE_LOG_KEY}"
```

**OpenTelemetry Collector.** Use a Collector when an SDK can only export
over gRPC, or to fan logs out to Forge and another backend. Receive OTLP
and forward it with the `otlphttp` exporter, which sends protobuf with gzip
by default:

```yaml
receivers:
  otlp:
    protocols:
      grpc:
        endpoint: 127.0.0.1:4317
      http:
        endpoint: 127.0.0.1:4318

exporters:
  otlphttp/forge:
    logs_endpoint: http://127.0.0.1:5341/v1/logs
    headers:
      Authorization: "Bearer ${env:FORGE_LOG_KEY}"

service:
  pipelines:
    logs:
      receivers: [otlp]
      exporters: [otlphttp/forge]
```

Point your SDK at the Collector, for example
`OTEL_EXPORTER_OTLP_LOGS_ENDPOINT=http://127.0.0.1:4317` with
`OTEL_EXPORTER_OTLP_LOGS_PROTOCOL=grpc`. Set these on the service yourself;
your values win over the ones Forge adds.

**Not supported.** Promtail and Grafana Alloy send Loki's snappy-compressed
protobuf format, and Forge answers `415`. Filebeat and Logstash's `elasticsearch`
output check the cluster with `GET /` before they send, which Forge does
not answer.

#### Send syslog or GELF

Each node receives syslog on port `5514` and GELF on port `12201`, UDP and
TCP, on `127.0.0.1` and on the Docker bridge gateway (`forge-node` in
containers). These messages carry no key. Name the service in the message
instead:

| Format | Put the service name in |
| --- | --- |
| Syslog RFC 5424 | `APP-NAME` (`logger -t`) |
| Syslog RFC 3164 | `TAG`, the part before `:` |
| GELF | The additional field `_service`, or `_forge.app` |

Use `<environment>/<name>`, for example `prod/api`, or the bare name when
only one service on the node has it. A message whose name matches no
service on that node is still stored, as a node event: people with `view`
on the node see it, with no service. For every field and limit, see
[Log ingest formats: node receivers](/docs/reference/log-ingest-formats/#node-receivers).

#### Collect log files

Use this when the app writes its log to files and cannot send to the
listener. The node's helper tails the files and stores each line with
source `file`. This needs no key, but it needs `deploy` on the service's
environment, a Linux node whose agent reports the `log_files` fact, and
**Collect container logs and metrics** on for the node (the default).

1. Make the app write its log inside the service's folder,
   `/srv/forge/apps/<environment>/<service>`, or inside a folder the
   service bind-mounts from the host. The node reads no file anywhere
   else, and ignores a link that resolves outside these folders. For a
   container, point the log at the container side of a bind mount, for
   example `/app/logs` in a container that mounts
   `/srv/forge/apps/prod/api/logs:/app/logs`.
2. On the service's page, open the **Configuration** tab, then the
   **Storage** section. Under **Log files**, enter one host path per line, for
   example `/srv/forge/apps/prod/api/logs/*.log`. Use the host path, not
   the path inside a container. `*` and `?` work in the file name only.
   From a terminal, use one `--log-file` per path:

   ```sh
   forge services update api --environment prod \
     --log-file '/srv/forge/apps/prod/api/logs/*.log' --yes
   ```

   The flags replace the whole list; `--log-file ''` clears it. Quote a
   pattern so the shell does not expand it.
3. Select **Save and deploy**, or deploy from a terminal, so the nodes get
   the list:

   ```sh
   forge services deploy api --environment prod --wait --yes
   ```

4. Write a line to the file, wait a few seconds, and run
   `forge logs -s api --environment prod --source file --from 5m`. The
   event carries the path in its `file` property.

The node polls every second. It starts at the end of the files that exist
when it first scans them, so older lines are not imported. A file that
appears later, such as the new file after logrotate, is read from the
start, within about 15 seconds. Lines are read like container output: a
level prefix, JSON or logfmt sets the level, and stack traces are joined.
For every limit, see
[Log ingest formats: log files](/docs/reference/log-ingest-formats/#log-files).

:::caution
The receivers check no credential. Any process on the node, and any
container through the bridge gateway, can write events into any service on
that node by naming it. Use an ingest key and an HTTP format when you must
trust who sent an event. See
[Security model](/docs/concepts/security-model/#syslog-and-gelf-receivers).
:::

**`logger` (util-linux).** One RFC 5424 message over TCP:

```sh
logger -n 127.0.0.1 -P 5514 -T --rfc5424 -t prod/api "hello"
```

**rsyslog.** Forward a program's messages in RFC 5424 over TCP. Save this
as `/etc/rsyslog.d/60-forge.conf` and run `sudo systemctl restart rsyslog`:

```text
global(parser.permitSlashInProgramName="on")
if $programname == 'prod/api' then @@127.0.0.1:5514;RSYSLOG_SyslogProtocol23Format
```

rsyslog cuts a program name at `/` unless `parser.permitSlashInProgramName`
is on; with bare service names you can leave that line out. `*.*
@@127.0.0.1:5514;RSYSLOG_SyslogProtocol23Format` forwards the whole system
log; whatever names no service is stored as node events. To take in
devices on the network, let rsyslog listen on `514` (`imudp`, `imtcp`) on
the node and forward the same way; the receivers themselves are not
reachable from the network.

**Docker's `gelf` log driver.** For a container you run yourself on the
node:

```sh
docker run -d --name api-1 --label forge.app=prod/api \
  --log-driver gelf \
  --log-opt gelf-address=udp://127.0.0.1:12201 \
  --log-opt labels=forge.app \
  <image>
```

`labels=forge.app` makes the driver add the label as the field
`_forge.app`, which names the service. Containers Forge deploys already
carry `forge.app`. The Docker daemon sends from the host, so `127.0.0.1`
works. Forge also collects every container's output itself, and Docker
keeps `docker logs` working next to the `gelf` driver, so each line is
stored twice unless you exclude the container from collection (see
[Turn collection off](/docs/concepts/container-logs/#turn-collection-off)).

**Python (`logging`).** Syslog over UDP, with the service name as the tag.
In a container, use `("forge-node", 5514)`:

```python
import logging
import logging.handlers
import socket

handler = logging.handlers.SysLogHandler(address=("127.0.0.1", 5514), socktype=socket.SOCK_DGRAM)
handler.setFormatter(logging.Formatter("prod/api: %(message)s"))

log = logging.getLogger("api")
log.addHandler(handler)
log.setLevel(logging.INFO)
log.warning("disk almost full")
```

The handler maps Python levels to syslog severities, so `warning` arrives
as `Warning` and `critical` as `Fatal`. TCP works too
(`socktype=socket.SOCK_STREAM`): the receiver also ends a message at the NUL
byte the handler sends instead of a newline.

#### What the answers mean

The node's listener answers once the body is in its spool; it does not
parse the events, so a malformed line is skipped later, when the worker
stores the file. The server parses the batch first and refuses a malformed
one with `400`. See [Log ingest formats](/docs/reference/log-ingest-formats/#answers)
for every format's answer.

### 4. Read the logs

1. Go to **Observe → Logs**, or select **Open log stream** on the
   service's page to open it filtered to that service. Choose the time to
   look at first: **15 m**, **1 h**, **6 h**, **24 h**, **7 d**, **All**, or
   **Custom** for a start and end date. Every other filter and the search
   work inside that time. Select a bar of the chart to zoom into it, or
   drag over several to zoom into all of them. **Reset zoom** goes back to
   the range you had before.
2. Open the **Service** filter, or keep **All services** to see every
   service you may read. Services are grouped by project, then environment,
   so services with the same name in different environments stay apart.
   You see the project and environment names of every service in the list,
   also when your access covers only that service, and the filter shows a
   selected service with both (`shop/staging/api`).
   Tick a project or an environment to select all its services, or tick
   single services. For a service that runs on two or more nodes, expand it
   and tick single nodes to see only what those nodes sent. Ticking a whole
   service also shows its events whose node is unknown. Each project and
   environment shows how many services it holds (`1 service`), and each
   service how many nodes it runs on (`2 nodes`). The search box at
   the top filters projects, environments, services and node names. Use the arrow keys to move, Space to tick, and Right or Left to
   expand or collapse.
3. Narrow the stream with the second filter row:
   - **Source**: **Sent by services** (sent with an ingest key),
     **Container output** (lines the nodes collect from Docker, see
     [Container log collection](/docs/concepts/container-logs/)),
     **Native service journal** (journald output of native services),
     **Log files** (lines of the files a service lists),
     **Syslog** or **GELF** (received by the nodes' receivers).
   - **Node** (several), **Container** and **Stack**: the options come from
     the loaded events.
   - **Clear filters** resets them.

   The filters are kept in the URL: `/logs?source=container&node=<node-id>&container=<container-name>&stack=<stack>`.
   `source` is `ingest`, `container`, `journal`, `file`, `syslog` or `gelf`.
   `node` takes comma-separated node ids. Container lines, syslog and GELF
   messages that belong to no service need `view` on their node.

   **Reset** beside the filters clears all of it: the time range, the services,
   these filters, the levels and the search. It also stops **Live**.
4. Select levels above the chart to show only those levels. Each shows how
   many events it has in the chosen time. An application can also have
   [levels of its own](#levels-of-your-own).
5. Type in the search box and press Enter or select **Run**. Words find
   events that contain all of them; conditions such as
   `Customer = 'acme' AND StatusCode >= 500` compare properties. See
   [Search the logs](#search-the-logs). **Run** with an unchanged or empty
   search loads the logs again.
6. Rows are grouped by day under a header (**Today**, **Yesterday**, or the
   date), so each row shows only the time. Each row puts the message first:
   - The coloured stripe on the left and a badge after the time show the
     level: **VRB**, **DBG**, **INF**, **WRN**, **ERR** or **FTL**. The stripe
     is wider for warnings and worse.
   - The message follows the time. A long message shows its first two lines
     (three on a phone, where it wraps onto its own line below the time).
   - When the rows come from more than one source, a tag on the right shows
     it: **app** (sent by a service), **ctr** (container output), **jrnl**
     (native service journal), **file** (log file), **sys** (syslog) or
     **gelf** (GELF).
   - Muted text shows where the event came from, at the end of the row on a
     wide window and on a second line on a narrower one: the service and
     its project/environment (or the container name for a line without a
     service, without its stack prefix), `@` and the node, **stderr**,
     **exception** when the event has one, and the trace id. Parts the filter
     already fixes are left out: with one service selected, rows don't repeat
     it, and with one node selected, they don't repeat the node. Hover the
     line for the full path.

   Select a row to expand it. It shows the full message, the node, the **Source** (`ingest`,
   `container · stdout|stderr`, `journal`, `file`, `syslog` or `gelf`), the
   **Container** (a link to its page; the unit name for a journal line), the
   **Container id** and the **Stack**, the properties, the exception, the
   trace and span ids and when Forge ingested the event. Select
   **= filter** next to a property to find only events with that value, or
   **≠ hide** to leave them out. Both add a condition to the search.
7. Scroll down to load older events, or select **Load more**.
8. Select **Live**, next to **Run**, to show new events as they arrive.
   The page asks for new events every 2 seconds. While nothing new arrives
   it asks less often, down to every 10 seconds, and it is back at 2 seconds
   with the next event. Select **Live** again, or **Run**, to stop.

![The Logs page filtered to one service, with the level histogram, the filters and one expanded event showing its properties](../../../assets/screenshots/application-logs-logs-page.webp)

To search from a terminal or a script, use
[`forge logs`](/docs/reference/cli/logs/). It takes the same filters as the
page, and prints the newest events oldest first:

```sh
forge logs -s <service> --environment <environment> --level error,fatal --from 2h
```

```text
TIME                     LEVEL  SERVICE  NODE   MESSAGE
2026-12-22 08:14:02 UTC  Error  api      lab-b  Payment provider timed out
2026-12-22 09:40:51 UTC  Fatal  api      lab-c  Could not open the database
```

Add `-f` to keep printing new events, one line each, until you press
<kbd>Ctrl</kbd>+<kbd>C</kbd>. `-q "Customer = 'acme' AND timeout"` searches
like the search box, `--source container` shows container output, and
`-o json` gives every field of each event. With no matching events the
table prints `no rows`.

The histogram above the stream counts the events per level that the filters
and the time range select, the same events as in the list. With **All** it
starts on the day of the first one. Select the number of events to hide or show it; the
browser remembers your choice.

### Search the logs

The search box takes words, conditions, or both:

| Search | Finds |
| --- | --- |
| `payment failed` | Events whose message or exception contains both words, in any order and any case |
| `"payment failed"` | The phrase as written, in any case |
| `Customer = 'acme'` | Events whose property `Customer` is exactly `acme` |
| `StatusCode >= 500 AND ElapsedMs > 1000` | Numbers compare as numbers |
| `DueDate >= '2026-10-16'` | Dates compare as times. A date without an offset is in your time zone |
| `Customer = 'acme' AND (StatusCode >= 500 OR NOT Path LIKE '/health%')` | Brackets group; `NOT` turns a condition around |
| `@Timestamp > now() - 1h` | The last hour, counted from when the search runs, so a saved search stays current |
| `@Environment = 'staging' AND timeout` | A field of the event together with a word |

Conditions:

| Condition | Meaning |
| --- | --- |
| `=`, `!=` (or `<>`), `<`, `<=`, `>`, `>=` | Compare. `=` on text is exact, including case |
| `IN ('a', 'b')`, `NOT IN (…)` | One of the values, or none of them |
| `LIKE 'pattern'`, `NOT LIKE` | `%` stands for any text and `_` for one character; any case. `\%` and `\_` mean the character itself |
| `CONTAINS`, `STARTS WITH`, `ENDS WITH` | Part of the text, any case; each also with `NOT` |
| `BETWEEN 500 AND 599` | From the first value to the second, both included |
| `IS NULL`, `IS NOT NULL` | The event does not have the property, or has it |

`AND` binds before `OR`, as in SQL. Words and conditions next to each other
combine with `AND`. `!=` and `NOT IN` find only events that have the
property; `NOT (Customer = 'acme')` also finds events without it.

Names that start with `@` are fields of the event itself: `@Level`,
`@Message`, `@MessageTemplate`, `@Exception`, `@Timestamp`, `@Ingested`,
`@Service`, `@Environment`, `@Project`, `@Node`, `@Source`, `@Stream`,
`@Container`, `@ContainerId`, `@Stack`, `@TraceId`, `@SpanId` and
`@EventType`. Levels are ordered, so `@Level >= 'Warning'` works. Write a
nested property with dots (`User.Address.City`) and a name with spaces or
other characters in double quotes (`"Order Id" = 7`).

`now()` is the time the search runs. Take time off it with `-`, or add with
`+`: `now() - 30m`, `now() - 1h30m`, `now() - 7d`. The units are `s`, `m`,
`h`, `d` and `w`. It works wherever a date does, also on your own
properties: `DueDate < now()`.

While you type:

- The box suggests property names from recent events, the conditions, and
  the values a property had. When one service writes most of the events, the
  names of the others are suggested too. <kbd>Tab</kbd> takes the marked suggestion,
  the arrow keys choose another one and <kbd>Esc</kbd> closes the list.
- <kbd>Enter</kbd> runs the search and leaves the cursor in the box, so you
  can go on typing; <kbd>Shift</kbd>+<kbd>Enter</kbd> starts a new line. The box grows with the text. The buttons on its right clear
  it, lay a long search out over lines, and make the box larger.
- In an empty box, the list also offers your recent searches. The browser
  keeps them; use a signal to keep one for good.

A search Forge cannot read changes nothing: the page marks the place and
says what is wrong. **Search for it as text** finds the same characters as
plain text instead, for example `status=500` inside a container's output.
A search has at most 4000 characters and 100 conditions.

### Count the values of a property

To see which customers, paths or status codes are behind a group of events:

1. Filter the logs, for example search `StatusCode >= 500`.
2. Select an event to open it, and point at the property, for example
   `Customer`.
3. Select **top values**. The list shows the ten most frequent values, how
   many events have each, and how many different values there are.
4. Select a value to filter by it, or **≠ hide** to leave it out.

Forge counts every event the filters select, not only those loaded on the
page. It works for `Service`, `Environment`, `Node` and the other fields of
an event too. From the command line, use
[`forge logs --top Customer`](/docs/reference/cli/logs/#forge-logs).

### See what happened around an event

A search finds the error; what led to it is often in events the search
leaves out. Open the event and select **events around this one** beside its
time. A panel shows the 15 events just before and just after it, newest
first, with the event marked. The search and the other filters do not apply
there.

Choose **Same service**, **Same container**, **Same node** or **Everything**
at the top, and **Show more** at either end. The panel looks up to 24 hours
to each side and shows only what you may read.

### Export the events

**Export** at the top of the page saves the events that match the filters,
newest first, up to 100,000:

- **CSV** for a spreadsheet. Times are in UTC, and the properties are one
  column of JSON. Text that a spreadsheet would run as a formula gets a `'`
  in front. Excel shows only minutes and seconds of the time until you give
  the column a format such as `yyyy-mm-dd hh:mm:ss.000`.
- **JSON lines** for scripts: one event per line, with the fields of the
  [event object](/docs/reference/rest-api/#event-object).

The export needs no more rights than the page itself, and each one is in the
[audit log](/docs/guides/search-audit-log/) as `logs.export`, with the search. From the command
line, use [`forge logs --export errors.csv`](/docs/reference/cli/logs/#forge-logs).
To copy the whole store instead, use the export in
[Settings → Analytics](/docs/guides/analytics-settings/).

### Levels of your own

Forge has six levels: Verbose, Debug, Information, Warning, Error and Fatal.
When an application sends another one, such as `Audit` or `Security`, Forge
keeps that name and counts the event under the nearest of the six:

| The application sends | Counts as |
| --- | --- |
| `notice` | Information |
| `alert`, `emergency`, `emerg` | Fatal |
| `finest`, `finer`, `silly`, `all`, or a number below 20 | Verbose |
| `fine`, `config`, `http`, or 20 to 29 | Debug |
| `success`, `audit`, or 30 to 39 | Information |
| 40 to 49 | Warning |
| `severe`, `failure`, `failed`, or 50 to 59 | Error |
| `panic`, `dpanic`, or 60 and above | Fatal |
| Any other name | Information; Warning for a line a container writes to stderr |

The row shows the application's own name, and `@Level = 'Audit'` finds
exactly those events. The colour, the counts above the chart and searches
such as `@Level >= 'Warning'` go by the level it counts as. Names are kept
up to 40 characters. Events stored before Forge 0.1.10 do not have them, and
`notice`, `alert` and `emergency` are kept from Forge 0.1.11 on.

Other spellings of the six, such as `warn`, `trace` or `critical`, are not
names of their own: `trace` is Verbose and `critical` is Fatal.

### 5. Save filters as signals

A signal is a named filter you apply with one click, like a signal in Seq.
It keeps everything the page filters on: services, nodes, levels, source,
container, stack and the search text with its conditions. For
example, when a service's workers each log their name in a `Worker`
property, one signal per worker gives quick filtering:

1. Filter the logs, for example select the service and search
   `Worker = 'pm-rotation'`, and select **Warning** and **Error**.
2. In the **Signals** row below the search box, select **Save filter**.
3. Enter a **Name**, for example `Rotation worker problems`, and select
   **Save signal**. The dialog lists what the signal keeps.
4. Select the signal's chip to apply it. The chip of the applied signal is
   highlighted; select it again to clear the filter.
5. Open the menu (**…**) on a chip for the rest: **Add to the current
   filter** joins the signal's search to yours with `AND` and takes over its
   other filters, **Save the current
   filter here** replaces what it keeps, and **Rename…** and **Delete…** do
   what they say. The time range is not part of a signal.

Signals are personal: only you see yours, and no role can read another
user's. A signal stores the filter, not the events, so applying it shows
only what you may read. You can hold up to 50 signals. **Save filter** is
unavailable when nothing is filtered or the filter is already saved. To
manage signals from a script, use the
[REST API](/docs/reference/rest-api/#log-signals) through `forge api call`.

## Verify

1. On the node, as the service's user, send one event with one of the curl
   examples in step 3 and the service's `FORGE_LOG_URL` and `FORGE_LOG_KEY`.
   With **Inject a log key**, read the key from the service's environment.
   For a container, run it inside the container
   (`docker exec -it forge-app-<environment>-<service> sh`).
2. Check that the response is a `2xx` status: `201` for Seq and JSON lines,
   `200` for OpenTelemetry and Elasticsearch bulk, `204` for Loki.
3. Open **Logs**, pick the service and find the event at the top of the
   stream. From a node it appears after the spool seals and uploads the
   file, about 10 seconds by default.
4. Off the fleet, the key's last use time on the service page is set.
   Forge updates it at most once a minute.
5. For syslog, run the `logger` example on the node, then
   `forge logs --source syslog --from 5m`. The event shows the service
   named in the message, or no service when the name matched none.
6. For log files, append a line to a listed file, then
   `forge logs --source file --from 5m`. The event shows the service and
   the path in its `file` property.

## Common mistakes

- **Putting the key in source code.** Pass it as an environment variable,
  or let Forge inject it with **Inject a log key**.
- **Sending to the server URL from a node.** Use `FORGE_LOG_URL` on the
  node: the node keeps events in its spool when the network fails, and
  node filters work.
- **Using a gRPC OpenTelemetry exporter.** Forge serves OTLP over HTTP
  only.
- **Expecting events at once.** From a node, events appear after the spool
  uploads them, about 10 seconds.
- **Searching with `--from` older than the retention or lookback.** Older
  events are gone or out of reach; the search does not say so.
- **Piping `forge logs purge` in a script.** Purges ask you to type the
  service name (or `purge` with `--all`); they need a terminal.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `401 invalid_api_key` (server) or `401 missing or unknown API key` (node) | No `X-Seq-ApiKey`, `X-Forge-Log-Key` or `Authorization: Bearer` header, a wrong key, or a revoked key | Check the variable that holds the key; create a new key if it was revoked. A revoked managed key comes back with the next deploy |
| `401` from an OpenTelemetry SDK | `OTEL_EXPORTER_OTLP_HEADERS` is not set; Forge sets only the endpoint and protocol by itself | Tick **Inject a log key** and deploy, or set `OTEL_EXPORTER_OTLP_HEADERS=Authorization=Bearer%20<token>` |
| `415` (`unsupported encoding or content type` on the node, `unsupported_media_type` on the server) | Protobuf sent to a path other than `/v1/logs` (Promtail, Grafana Alloy, Vector's `loki` sink with snappy), or a `Content-Encoding` other than `gzip` | Send protobuf only to `/v1/logs`; turn snappy, Brotli or deflate compression off or switch to gzip |
| An OpenTelemetry SDK logs export errors and no events arrive, with `401` ruled out | The exporter uses gRPC (the .NET default, or the Python `-grpc` package), which Forge does not serve | Use the HTTP exporter: `OTEL_EXPORTER_OTLP_LOGS_PROTOCOL=http/protobuf`, `OtlpExportProtocol.HttpProtobuf` in .NET, the `-proto-http` package in Python |
| `400 the body could not be read` (node) or `400` with a gzip, UTF-8 or protobuf message (server) | Invalid gzip, a body that is not UTF-8 JSON, or an OTLP protobuf body that is not a logs request | Check the client's `Content-Type` and `Content-Encoding` headers match the body |
| Vector's `elasticsearch` sink fails at start, or Filebeat or Logstash never send | They ask the cluster for its health or version first, which Forge does not answer | In Vector, set `healthcheck.enabled = false` and `api_version = "v8"`. Filebeat and Logstash are not supported; use Fluent Bit or Vector |
| `404` from the listener | The path is not one of the ingest paths | Use `/api/events/raw`, `/v1/logs`, `/api/ingest/ndjson`, `/loki/api/v1/push` or `/_bulk`; Seq clients take `FORGE_LOG_URL` without a path |
| `401` from the node with a valid key | The key belongs to a service that is not placed on this node, or the node has not had a heartbeat since the key was created | Send with the key of a service on this node; wait a few seconds after creating a key |
| `Connection refused` on `127.0.0.1:5341` | The node runs no listener: analytics is off on the server, or the agent is from an older release | Turn on analytics; [update the agent](/docs/guides/update-agents/) |
| `Could not resolve host: forge-node` in a container | The container was not deployed by Forge as a service or stack, or its stack was deployed before Forge added the entry | Redeploy the service or stack, or add `forge-node:host-gateway` to the container's extra hosts |
| Containers time out or get `Connection refused` on `forge-node:5341`, and the node page says **Structured logs from containers can't reach this node's log listener** | The host firewall's `INPUT` chain refuses traffic from containers to the Docker bridge gateway. The helper adds a rule to a raw `iptables` chain, but it is missing, or the firewall is nftables, which Forge does not edit | For iptables, wait up to 5 minutes: the helper checks the rule again and adds it back. For nftables, allow TCP `5341` in on `docker0`, the Compose bridges (`br-…`) and the cluster container bridges (`fg…`) to the bridge gateway yourself. See [Network ports](/docs/reference/network-ports/#nodes) |
| `Connection refused` from `forge-node:5341`, and the agent logged that the Docker bridge gateway is not on this host | The node runs in a container and uses the host's Docker socket, so the bridge address is not its own | Run the app on the node itself and use `http://127.0.0.1:5341`, or send to the server URL |
| `429 the node's log spool is full` | The node cannot upload (TCP `3832` blocked or the worker down) and the spool reached its cap, or the node's disk is below the free-space floor (256 MiB) | Open TCP `3832` from the node to the control plane; free disk on the node. Clients that retry resend the batch |
| `429 rate limited` | A container sends more than 50 requests a second with one key | Send larger batches less often; a platform administrator can raise `[analytics.listener] rate_per_sec` |
| `413 body too large` from the node | A request body is over 1 MiB | Lower the client's batch size |
| Events from a node never appear, the node answers `2xx` | The node cannot reach the worker on TCP `3832`, or the body does not match the path's format | Open the port; check the agent's log for upload errors; check the body against [Log ingest formats](/docs/reference/log-ingest-formats/) |
| `400 line N is not a JSON object` (server) | A CLEF or JSON line is not one JSON object, or an OTLP or Loki body is not the expected document | Send one JSON object per line, with no wrapping array |
| `400 a batch holds at most 10000 events` | The request holds more than 10,000 events | Lower the client's batch size |
| `503 analytics_off` | `[analytics] engine = "off"` | Turn on analytics; see [Configuration](/docs/reference/configuration/#analytics) |
| `503 analytics_worker_missing`; the **Logs** page and the service's **Logging** section say "analytics unavailable: the forge-analytics-worker binary is not installed next to forge-server" | The `forge-analytics-worker` binary is not installed next to `forge-server` | Install it there (or set `[analytics] worker_binary`); Forge starts it within 30 seconds of the file appearing. See [Configure analytics retention and limits](/docs/guides/analytics-settings/#troubleshooting) |
| `503 analytics_unavailable` | The analytics database cannot be reached | Check the database; clients that retry (Serilog's durable sink) resend the batch |
| `503 ingest_busy` | More ingest requests arrive than the analytics database can store: over 4,096 requests, or more than the queued-bytes limit (default 256 MiB), are waiting | Send larger batches less often (Serilog's `batchPostingLimit`, `period`); clients that retry resend the batch. A platform administrator can raise the limit; see [Configure analytics retention and limits](/docs/guides/analytics-settings/) |
| `503 ingest_disk_low` | The analytics engine has less free disk than the minimum (default 1024 MiB) | Free disk or shorten retention; clients that retry resend the batch |
| `503 search_busy` on a search | Too many log searches run at once (default 8) | Retry shortly; a platform administrator can raise the limit |
| A search shows no events older than some days | A maximum search lookback is set | Ask a platform administrator; see [Configure analytics retention and limits](/docs/guides/analytics-settings/) |
| Events show the wrong time | The event time comes from the app's clock (`@t`, `timeUnixNano`, `ts`) | Fix the clock on the node; retention still counts from the ingest time |
| A long message ends in `…` | Messages, templates and exceptions are cut at 32 KiB | Log less per event, or move large data out of the message |
| The event is in **Information** though the app logged another level | Forge did not recognise the level name | Use a standard name such as `Warning`, `warn` or `error` |
| A node filter shows no events, but the whole service does | The app sends to the server URL, so Forge cannot match the event to a node | Send to `FORGE_LOG_URL` on the node, or add a `MachineName` property (Serilog `Enrich.WithMachineName()`) |
| A container's stack trace shows as separate events | The continuation lines came more than 2 seconds after the line before them, arrived in a later upload, or the joined text passed 32 KiB. Lines without indentation or a known marker are not joined | Send structured logs with an ingest key, where the exception travels in `@x`. See [Container log collection: multi-line events](/docs/concepts/container-logs/#multi-line-events) |
| A syslog or GELF event shows no service | The name in the message matches no service placed on that node, or a bare name that two services on the node have | Send `<environment>/<name>` in `APP-NAME`, the tag or `_service`; check that the service is placed on the node that received the message |
| No syslog or GELF events arrive | The sender is not on the node (the receivers do not listen on the network), the message has no valid `<PRI>`, the GELF body is not a JSON object, the GELF TCP message is compressed, or analytics is off | Send from the node or its containers, or relay through rsyslog on the node; check the message against [Log ingest formats](/docs/reference/log-ingest-formats/#node-receivers) |
| Containers cannot reach `forge-node:5514` or `forge-node:12201` | An nftables `input` chain refuses traffic from containers to the bridge gateway; the helper opens these ports only in a raw `iptables` chain | Allow the ports in on the container bridges to the bridge gateway. See [Network ports](/docs/reference/network-ports/#nodes) |
| Some syslog or GELF messages are missing under load | The receiver's queue (10,000 messages) or the spool was full, so messages were dropped | Send less, or check that the node uploads to the worker on TCP `3832` |
| A native service's journal lines are missing | Container collection is off for the node, the unit is not a deployed or adopted service, or the lines were written before collection started | Turn **Collect container logs and metrics** on in the node's **Details** tab |
| No `file` events appear for a listed log file | The file's resolved path is outside `/srv/forge/apps/<environment>/<service>` and the host side of the service's bind mounts, or it is a link that leads outside them | Move the log into the service's folder or a bind-mounted folder. For a container, list the host path, not the path inside the container |
| A deploy fails with `this node's agent is too old to tail log files; update the agent first` | The node's agent does not report the `log_files` fact, or the node runs Windows, which does not tail files | Update the agent (see [Update agents](/docs/guides/update-agents/)); keep `log_files` empty for Windows nodes |
| Saving the service answers `400` with `` log file `<pattern>`: an absolute path, wildcards (* ?) only in the file name, no `..` `` or `log files: at most 16 patterns` | The pattern is relative, has `*`, `?` or `[` in a folder, or contains `..`, or there are more than 16 patterns | List each folder explicitly, for example `/srv/forge/apps/prod/api/logs/*.log`, and keep to 16 patterns |
| Log file lines stop or never start, and container lines are missing too | **Collect container logs and metrics** is off for the node; log files share that switch | Turn it on in the node's **Details** tab |
| Lines written before the deploy, or before the node first scanned the file, are missing | The node starts at the end of files that exist at its first scan; it does not import history | Expected. Send older logs another way, for example with a [log shipper](#log-shippers) |
| A few log file lines show twice, or are missing, after the node restarted | The helper saves file positions every 15 seconds, so a crash repeats or skips up to that window | Expected; send structured logs with an ingest key when you need every line exactly |
| **No log events yet** | No event arrived for the services you may read | Check the key, the URL and that the client flushed |
| `forge logs` prints `no rows` | No event matches the filters in the window | Widen `--from`, drop `--level` or `--source`, and check the service name and `--environment` |
| `forge logs` exits with `2` on a service name | The name matches services in more than one environment | Pass `--environment` |

## Next steps

- [Analytics and the two databases](/docs/concepts/analytics/#how-service-logs-are-stored)
  explains how logs are stored and kept.
- [Log ingest formats](/docs/reference/log-ingest-formats/) maps every
  format's fields onto an event.
- [REST API: service logs](/docs/reference/rest-api/#service-logs) lists
  every endpoint and field.
- [Configuration: `[analytics.listener]`](/docs/reference/configuration/#analyticslistener)
  lists the node listener's limits.
- [Cedar schema](/docs/reference/cedar-schema/#actions) lists `log.read` and
  `log.manage` per role.
