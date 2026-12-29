---
title: forge services
description: Create, adopt, change, place, deploy, inspect and delete services from the command line.
sidebar:
  order: 9
---

`forge services` works with services: what runs in an environment, as a
systemd unit or a container. It uses the same
[service endpoints](/docs/reference/rest-api/#services) as the console.
For a walkthrough, see [Services](/docs/guides/services/). For the model,
see [Projects, environments and services](/docs/concepts/projects-environments-services/).
Every command takes the [global flags](/docs/reference/cli/#global-flags).

`<service>` is a service id or name. A name must match exactly one
service you can see; when it matches several, the command exits with `2`
(`ambiguous`) and lists the ids. Pass `--environment` (id or name) or the id.
`--node` takes a node id, hostname or display name.

:::note
Services that a Compose stack registered belong to the stack. `forge services
action`, `deploy` and `delete` refuse them with exit `7` (`conflict`). Use
[`forge stacks service`](/docs/reference/cli/stacks/#forge-stacks-service) and the
other [`forge stacks`](/docs/reference/cli/stacks/) commands for them. `list` and
`show` include them.
:::

## Permissions

| Commands | Cedar action | Scope | MFA |
| --- | --- | --- | --- |
| `list`, `show`, `action … status`, `logs`, `traffic` | `view` | the service's environment | no |
| `create`, `update`, `place`, `remove`, `action … start`, `stop`, `restart`, `deploy`, `delete`, `adopt`, `traffic --unhealthy` | `deploy` | the service's environment | no |
| `place` | `server.manage` | each node in `--node` | no |
| `plan`, `apply`, `scale` | `deploy` | the environment | no |
| `apply`, `scale` | `server.manage` | each node a service is added to | no |
| `apply`, `scale` with privileged settings or mounts | `stack.privileged` | the environment | yes |
| `export` | `view` | the service or environment | no |
| `files …` | `file.read`, `file.write` (changes) | the app root on each node | changes: yes |
| `deploy` when a node lacks a runtime the definition lists in `dependencies`, or Docker Engine for a container | `package.manage` | each node that lacks it | yes (step-up) |
| `deploy` with a container volume outside the app's folder and the node's approved file roots | `stack.privileged` | the service's environment | yes |
| `adopt` | `server.manage`, `container.inspect_env` | the node | `container.inspect_env`: yes |
| `log-keys list`, `log-keys create`, `log-keys revoke` | `log.manage` | the service | no |
| `log-keys reveal`, `reveal-env` | `secret.read`; refused with an API key | the service's environment | yes |
| `convert-to-stack` | `deploy` | the service | no |
| `convert-to-stack` | `stack.manage` | the service's environment | no |
| `convert-to-stack` of a service with sealed variables | `secret.read`; refused with an API key | the service's environment | yes |
| `watch` (show) | `view` | the service | no |
| `watch --every`, `watch --off` | `deploy` | the service | no |

`deploy` is in the `platform_admin`, `workspace_admin`, `operator` and
`developer` roles. `package.manage` is in
`platform_admin`, `workspace_admin` and `operator`; `stack.privileged` is in
`platform_admin` and `workspace_admin`. `log.manage` is in
`platform_admin`, `workspace_admin`, `operator` and `developer`;
`secret.read` is in `platform_admin` and `workspace_admin`. See the
[Cedar schema](/docs/reference/cedar-schema/).

## Commands

| Command | What it does |
| --- | --- |
| [`forge services list`](#forge-services-list) | Lists the services and services you can see |
| [`forge services show`](#forge-services-show) | Shows one service with its instances |
| [`forge services health`](#forge-services-health) | Shows the service's health checks with their latest result |
| [`forge services set-health`](#forge-services-set-health) | Sets the service's health checks |
| [`forge services action`](#forge-services-action) | Runs `start`, `stop`, `restart` or `status` on one instance |
| [`forge services deploy`](#forge-services-deploy) | Deploys the service on its nodes, installing missing runtimes and Docker Engine first |
| [`forge services delete`](#forge-services-delete) | Deletes a service that runs on no node |
| [`forge services create`](#forge-services-create) | Creates a service from flags, from a JSON definition, or both |
| [`forge services update`](#forge-services-update) | Changes single fields of a service's definition, or replaces it from a file |
| [`forge services place`](#forge-services-place) | Sets the nodes the service is placed on, each as active or standby |
| [`forge services traffic`](#forge-services-traffic) | Shows or sets whether unhealthy copies leave the service's endpoints |
| [`forge services adopt`](#forge-services-adopt) | Turns a running container into a service without restarting it |
| [`forge services logs`](#forge-services-logs) | Prints or follows one instance's log lines |
| [`forge services remove`](#forge-services-remove) | Takes the service off one node |
| [`forge services files ls`](#forge-services-files-ls) | Lists a folder of the app root on its nodes |
| [`forge services files upload`](#forge-services-files-upload) | Uploads a file to the app root on every node |
| [`forge services files extract`](#forge-services-files-extract) | Unpacks an archive in the app root on every node |
| [`forge services files mkdir`](#forge-services-files-mkdir) | Creates a folder in the app root on every node |
| [`forge services log-keys list`](#forge-services-log-keys-list) | Lists a service's log ingest keys, never their tokens |
| [`forge services log-keys create`](#forge-services-log-keys-create) | Creates a log ingest key and prints its token |
| [`forge services log-keys revoke`](#forge-services-log-keys-revoke) | Revokes a log ingest key |
| [`forge services log-keys reveal`](#forge-services-log-keys-reveal) | Prints a log ingest key's token again (admins, MFA, audited) |
| [`forge services reveal-env`](#forge-services-reveal-env) | Prints the stored value of a sealed variable (admins, MFA, audited) |
| [`forge services plan`](#forge-services-plan) | Shows what applying a Compose-format services file would change |
| [`forge services apply`](#forge-services-apply) | Applies a Compose-format services file |
| [`forge services scale`](#forge-services-scale) | Changes the number of nodes a service runs on |
| [`forge services export`](#forge-services-export) | Prints services as a Compose-format services file |
| [`forge services convert-to-stack`](#forge-services-convert-to-stack) | Creates a compose stack from a container service, with its variables in the stack's sealed `.env` |
| [`forge services watch`](#forge-services-watch) | Shows, sets or stops the watch that redeploys the service when its image tag moves |

### forge services list

Lists the services and services you can see, with how many of their
instances run. Needs `view` on each service's environment; others are left
out.

**Synopsis**

```text
forge services list [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--environment <ENVIRONMENT>` | environment id or name | all environments | no | Only this environment | `--environment lab` |
| `--cluster <CLUSTER>` | cluster id, name or abbreviation (case-insensitive) | all clusters | no | Only services in this cluster's environments. Ignored when you pass `--environment` | `--cluster <cluster-name>` |
| `--limit <N>` | integer | `50` | no | Rows per page. `0` prints every row | `--limit 100` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print. The footer under the table says which page comes next | `--page 2` |
| `--all` | flag | off | no | Every row on one page (same as `--limit 0`). Cannot be combined with `--page` | `--all` |

**Examples**

```sh
# Every service you can see
forge services list
# Services in one environment
forge services list --environment <environment>
# Services in one cluster, by name or abbreviation
forge services list --cluster <cluster-name>
```

**Output**

The capture comes from a lab with no services:

```text
ID  NAME  RUNTIME  ENVIRONMENT  RUNNING
```

`RUNNING` is `<running>/<instances>`, such as `1/2`: the instances whose
`state` is `active` or `running`, out of all instances. `state` is what the
node last reported for the unit or container. Forge's own `status`
(`pending`, `deployed`, `failed`, …) does not count, so an instance that is
`deployed` and has not reported a state yet is not counted as running.
`RUNTIME` is `systemd`, `container`, or the stack runtime for services a
Compose stack registered.

```json
{
  "result": [],
  "schema": "forge.cli/v1"
}
```

With services, each `result` item has the fields shown in
[`forge services show`](#forge-services-show) plus `instances_summary` (the
`RUNNING` value).

Exit codes: `0` success; `2` the environment or cluster name is ambiguous; `3`
not signed in; `6` no environment or cluster with that name.

**See also**: [`forge services show`](#forge-services-show),
[Services](/docs/guides/services/).

### forge services show

Shows one service as a readable summary: name, runtime and environment;
for a systemd service the unit
(`forge-app-<environment>-<service>.service`), the folder
(`/srv/forge/apps/<environment>/<service>`) and the account it runs as
(`<environment>-<service>`); the spec without empty fields (container-only fields
are left out for systemd services); the environment, with secret values
hidden; and one line per instance with the node's name, role, status and
state. When a vault item the service mounts as a file was rotated after its last deploy, a `redeploy` line says it needs a deploy (in JSON: `secrets_changed_at`, epoch ms, `null` otherwise). `forge services get` is an alias. Needs `view` on the service's
environment.

The table output adds two blocks when they apply:

- `privileged_approvals`: one line per node where a deploy with MFA approved
  the service's privileged settings, `<node>: approved by <principal> at
  <time> (matches the definition)`, or `(void: …)` with the reason once
  the definition changed in anything but the image tag, or the approval
  expired. `with an elevated key` after the principal means that no person
  verified a second factor. With `[security] privileged_approval_days` set,
  the line says until when webhooks and tag watches may use it. Only a matching
  approval lets a [webhook](/docs/guides/deploy-webhooks/#privileged-settings)
  or [watched tag](#forge-services-watch) deploy without MFA. From
  `GET /api/v1/services/{id}/privileged-approvals`.
- `tag_watch`: the [watched image tag](#forge-services-watch), as
  `every_minutes`, `window` (`HH:MM-HH:MM UTC`), `last_check`, `result`,
  `registry_digest`, `deployed_digest`, `failures` and `error`.

A server without these endpoints leaves the blocks out. `-o json` prints
the service record only.

**Synopsis**

```text
forge services show [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `billing-api` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab` |

**Examples**

```sh
# One service
forge services show <service>
# The state of each instance
forge -o json services show <service> | jq '.result.instances[] | {server_id, status, state}'
```

**Output**

```text
$ forge services show xcweb
name        xcweb
id          <service-id>
runtime     systemd
environment   lab-test
unit        forge-app-lab-test-xcweb.service
folder      /srv/forge/apps/lab-test/xcweb
user        lab-test-xcweb
spec:
  command      python3 -m http.server 8080
  listen_port  8080
  restart      yes
env         PORT=8080, TOKEN=(secret)
instances:
  NODE   ROLE    STATUS    STATE   ERROR
  lab-b  active  deployed  active  -
  lab-c  active  deployed  active  -
updated_at  2026-11-14 18:20:25
```

A container service with privileged settings and a watched tag also
shows, for example:

```text
privileged_approvals:
  lab-b: approved by user:<user-id> at 2026-11-30 09:12:40 UTC (matches the definition)
tag_watch:
  every_minutes    15
  window           02:00-05:00 UTC
  last_check       2026-12-01 03:15:02 UTC
  result           unchanged
  registry_digest  sha256:<digest>
  deployed_digest  sha256:<digest>
  failures         0
  error            null
```

The account is the readable name Forge tries first; a node gives the app a
hashed name only when that one is too long or taken. With `-o json`, the full
record:

```json
{
  "result": {
    "id": "<service-id>",
    "workspace_id": "<workspace-id>",
    "environment_id": "<environment-id>",
    "name": "<service>",
    "runtime": "systemd",
    "spec": { … },
    "env": [ … ],
    "created_by": { "id": "<user-id>", "type": "user" },
    "created_at": 1794590549602,
    "updated_at": 1794590549602,
    "instances": [
      {
        "service_id": "<service-id>",
        "server_id": "<node-id>",
        "role": "active",
        "status": "deployed",
        "state": "active",
        "last_job_id": "<job-id>",
        "last_error": null,
        "updated_at": 1794590549602
      }
    ]
  },
  "schema": "forge.cli/v1"
}
```

Shape from the server's schema; not captured on a live system. `role` is
`active` or `standby`. `status` is Forge's deploy state (`pending`,
`deploying`, `deployed`, `failed`, …); `state` is the last state the node
reported, in the runtime's own words: Docker's for a container (`running`,
`exited`, …), systemd's for a native service (`active`, `inactive`,
`failed`, …).

Exit codes: `0` success; `2` ambiguous name; `3` not signed in; `4` no
`view`; `6` no such service.

**See also**: [`forge services action`](#forge-services-action).

### forge services health

Shows the service's startup, readiness and liveness checks, one line per
check and node, with the latest result and its age, and a plain-language
summary of what each check does and when it changes state. `no data yet` means
the node has not reported a result. Works for the services of compose stacks
too, whose checks belong to the stack. Needs `health.view` on the service.
Change them with
[`forge services set-health`](#forge-services-set-health) or in the console;
see [Health checks](/docs/concepts/health-checks/).

**Synopsis**

```text
forge services health <SERVICE> [--environment <ENVIRONMENT>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | none | yes | The service | `api` |
| `--environment` | environment id or name | none | no | Needed when the name exists in several environments | `staging` |

**Examples**

```sh
# The checks of one service
forge services health api --environment staging

# The full policy as JSON, to edit and save with `forge services set-health --file`
forge -o json services health api | jq '.result.policy' > policy.json
```

**Output**

```text
PURPOSE    NAME     ENABLED  NODE   LAST RESULT          SUMMARY
startup    init     yes      lab-a  succeeded (3 h ago)  Check GET /health/startup on the node's port 8080 (http) every 5 s (timeout 2 s). Give up after 60 failures (the startup budget); readiness and liveness wait until it succeeds.
readiness  api      yes      lab-a  passing (12 s ago)   Check GET /health/ready on the node's port 8080 (http) every 10 s (timeout 2 s). Mark unready after 3 consecutive failures; ready again after 2 successes.
liveness   tcp      yes      lab-a  no data yet          Open a TCP connection to the node's port 8080 every 15 s (timeout 2 s). Report not live after 3 consecutive failures. Do not restart.
```

With `-o json`, the API response: `policy`, `summaries`, `instances` with the
results per node, `legacy_healthcheck` and `updated_at`. See
[REST API: Service health checks](/docs/reference/rest-api/#service-health-checks).

**Errors**

| Error | Cause | Fix |
| --- | --- | --- |
| `no service named ... that you can see` | Wrong name, or no access | Check the name and your roles |
| `403 Forbidden` | You lack `health.view` | Ask for a role on the environment |

### forge services set-health

Sets the service's health checks. Use flags to add, replace or remove one
check, or `--file` to replace the whole policy. The service's nodes run the
new checks at once, without a deploy. Prints the checks that now apply, and a
`warning:` line on standard error for each check that asks a port the service's
container does not publish.

Needs `health.configure` on the service, and `health.command` (MFA) when a
check in the file runs a command or a script.

**Synopsis**

```text
forge services set-health [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | none | yes | The service | `api` |
| `--http <PORT[/PATH]>` | port and path | none | no | Add an HTTP check of this port on the node; any 2xx answer passes. For a container, use the published port: 8080 with `8080:80` | `8080/healthz` |
| `--tcp <PORT>` | port | none | no | Add a check that connects to this port on the node | `5432` |
| `--for <PURPOSE>` | `startup`, `readiness` or `liveness` | `readiness` | no | What the check added or removed is for | `liveness` |
| `--name <NAME>` | check name | `http` or `tcp` | no | The new check's name. A check of the same name and purpose is replaced | `api` |
| `--remove <NAME>` | check name | none | no | Remove this check from the purpose in `--for` | `api` |
| `--default-checks <on\|off>` | switch | unchanged | no | Turn Forge's own checks on or off | `off` |
| `--clear` | flag | off | no | Remove every configured check first | |
| `-f`, `--file <FILE>` | path or `-` | none | no | Replace the policy with this [YAML or JSON](/docs/reference/health-policy/) file; not with the flags above | `policy.yaml` |
| `--environment` | environment id or name | none | no | Needed when the name exists in several environments | `staging` |
| `--yes` | flag | off | no | Save without asking | |

**Examples**

```sh
# Report the service as not live when /healthz stops answering
forge services set-health api --http 8080/healthz --for liveness

# Take that check off again
forge services set-health api --remove http --for liveness

# Save a whole policy
forge services set-health api --file policy.yaml --yes
```

Exit codes: `0` success; `2` nothing to change, or an invalid check or file;
`3` not signed in; `4` not allowed; `6` no such service. When someone saved
the service while you were editing, nothing changes and the command fails.

**See also**: [`forge services health`](#forge-services-health).

### forge services action

Runs an action on the service's instance on one node. `start`, `stop`
and `restart` ask first unless you pass `--yes` and need `deploy` on the
environment. `status` does not ask and needs `view`.

**Synopsis**

```text
forge services action [OPTIONS] <SERVICE> <ACTION>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `billing-api` |
| `<action>` | enum: `start`, `stop`, `restart`, `status`, `prepare` | — | yes | What to do. `prepare` creates the app folder, its user and the app root on the node before the first deploy, so you can upload code first | `restart` |
| `--node <NODE>` | node id, hostname or display name | the service's one node | when the service is placed on several nodes | The node of the instance. Without it, a service placed on one node uses that node; a service on no node exits with `2` (`service <service> is not placed on any node; run forge services place <service> --node <node> first`), on several with `2` (`service <service> runs on <n> nodes; pass --node`) | `--node web-01` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab` |
| `--yes` | flag | off | no | Skip the confirmation prompt for `start`, `stop` and `restart` | `--yes` |

**Examples**

```sh
# Ask the node for the instance's state
forge services action <service> status --node <node-name>
# Restart the instance without a prompt
forge services action <service> restart --node <node-name> --yes
# A service placed on one node: --node can be left out
forge services action <service> restart --yes
```

**Output**

The server waits up to 25 seconds for the node. With `-o json`, `result` is
one of:

```json
{ "job_id": "<job-id>", "status": "succeeded", "result": { … } }
```

```json
{ "job_id": "<job-id>", "status": "running" }
```

The table output prints the same object as a key/value list. Follow a
`running` job with [`forge jobs watch`](/docs/reference/cli/jobs/#forge-jobs-watch).

When the action fails on the node, the command exits `10` with the error
code `action_failed`. The table output prints the result first, with
`"status": "failed"` and the node's `error`, then the error message on
stderr. With `-o json`, stdout holds only the
[error document](/docs/reference/cli/#exit-codes). Shape from the server's schema;
not captured on a live system.

Exit codes: `0` the action succeeded or still runs; `1` you did not answer
`yes`; `2` an unknown action, an ambiguous name, or a change without `--yes`
where no prompt is possible; `3` not signed in; `4` no `deploy` (or `view`
for `status`); `6` no such service or node, or the service is not
placed on this node; `7` the service belongs to a Compose stack; `10`
the action failed on the node (`action_failed`).

**See also**: [`forge services show`](#forge-services-show),
[`forge stacks service`](/docs/reference/cli/stacks/#forge-stacks-service).

### forge services deploy

Deploys the service on the nodes it is placed on. It asks first unless
you pass `--yes`. Needs `deploy` on the environment.

Before the deploy, the server installs what a node lacks:

- each runtime the definition lists in `dependencies` that is not installed
  on the node in that version, or being installed;
- for a container, Docker Engine (the App Store package `docker`, version
  `stable`) on a Linux node that has none.

These are App Store installs. They need `package.manage` on the node with an
MFA-verified session; without it the command exits with `4` or `5` and
nothing starts. The deploy job of a node waits for that node's installs, up
to 45 minutes. It fails when a runtime install failed, and with `Docker
Engine failed to install on this node` when the Docker Engine install it
waited for failed.

Forge installs Docker Engine only on a node that is known to lack it:

| The node | What the deploy does |
| --- | --- |
| Has a Docker Engine installation from the App Store (installed, or being installed) | No install. The deploy job waits for a running install |
| Has no such installation, and answers that Docker is not available | Installs Docker Engine first |
| Has no such installation, and its Docker Engine answers (installed outside Forge) | No install |
| Is offline, or does not answer within 15 seconds | No install. The deploy job reports the node's own error |

:::note
Deploying to one node with
[`forge services action <service> deploy`](#forge-services-action) installs nothing. Use
`forge services deploy` for the first deploy on a node.
:::

**Synopsis**

```text
forge services deploy [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `billing-api` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab` |
| `--wait` | flag | off | no | Wait for the jobs and print them when they finish. When a release fails and Forge [rolls it back](/docs/concepts/deployments/#failure-and-automatic-rollback), wait for that too | `--wait` |
| `--wait-timeout-secs <WAIT_TIMEOUT_SECS>` | integer, seconds | `1800` | no | How long `--wait` waits. The jobs keep running after a timeout | `--wait-timeout-secs 600` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

**Examples**

```sh
# Deploy and wait for the result
forge services deploy <service> --wait --yes
# CI: never prompt, fail on a failed job
forge services deploy <service> --environment <environment> --wait --yes --non-interactive
```

**Output**

The jobs it started: the `package.action` install jobs first (Docker Engine,
then one per missing runtime and node), then one `app.action` job per node. When there are
install jobs, the table output first prints one line on stderr that names
the packages:

```text
Installing what the nodes lack first (docker): 1 install job(s). The deploy jobs wait for them.
JOB                     KIND            STATUS
<job-id>                package.action  queued
<job-id>                app.action      queued
```

With `--wait`, the same columns for the finished jobs. A failure ends with what
became of the release before, for example `Rolled back: release 1 is live again`;
the exit code is still `10`. With `-o json`,
`result` is an array of [job objects](/docs/reference/cli/jobs/#forge-jobs-get),
install jobs first, and the stderr line is not printed:

```json
{
  "result": [
    { "id": "<job-id>", "kind": "package.action", "status": "queued", "payload": { "package": "python", "action": "install", … }, … },
    { "id": "<job-id>", "kind": "app.action", "status": "queued", … }
  ],
  "schema": "forge.cli/v1"
}
```

Shape from the server's schema; not captured on a live system.

Exit codes: `0` success; `1` you did not answer `yes`; `2` an invalid
service spec, an ambiguous name, or a change without `--yes` where no
prompt is possible; `3` not signed in; `4` no `deploy` or `package.manage`;
`5` a runtime install needs an MFA-verified session; `6` no such
service; `7` the service is placed on no node (`the service is not placed
on any node yet: choose its nodes first (forge services place <service>
--node <node>, or Placement in the console)`), or belongs to a
Compose stack; `8` `--wait` timed out; `10` a job failed or was cancelled.

A deploy with privileged settings that you may not approve exits with `4`
or `5`, and the message lists them after `privileged settings of this
service:` (host paths outside the service's folder and the node's approved
read-write directory roots, read-only mounts inside `/etc`, added
capabilities, devices and sysctls).

**See also**: [`forge jobs watch`](/docs/reference/cli/jobs/#forge-jobs-watch),
[Services](/docs/guides/services/).

### forge services delete

Deletes a service and its log ingest keys. Every instance must be removed from its node first;
instances that were placed but never deployed (`pending`) do not count. When it
is still on a node, the command stops before it asks, and prints the commands
that take it off. Before it runs, it shows the service's name and asks you to type it, also when you passed an id; `--yes` cannot
skip this (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)). Needs `deploy` on the environment.

**Synopsis**

```text
forge services delete [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `billing-api` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab` |

**Examples**

```sh
# Delete a service; type its name when asked
forge services delete <service> --environment <environment>
```

**Output**

Nothing on success. With `-o json`, `result` is `null`. Shape from the
server's schema; not captured on a live system.

Exit codes: `0` success; `1` the text you typed did not match
(`cancelled`); `2` an ambiguous name, or no terminal to confirm on
(`confirmation_needs_terminal`); `3` not
signed in; `4` no `deploy`; `6` no such service; `7` the service
still runs on a node, or belongs to a Compose stack.

**See also**: [`forge services show`](#forge-services-show).

### forge services create

Creates a service (a service) in an environment. Give the definition
as flags, as a JSON file, or both: the file is the base and each flag
changes one of its fields. The CLI checks the body against the server's
schema before sending it. The command does not ask first; `--yes` is
accepted, so scripts can pass it to `create`, `update` and `deploy` alike.
Needs `deploy` on the environment.

The file may also be what
`forge -o json services show` prints, to copy a service. Its settings,
name and environment are used; its health check is not. Sealed variables
come without a value: pass each one with `--secret-env`, or the command
exits with `2` and names them.

Creating does not run anything. Next, pick the nodes with
[`forge services place`](#forge-services-place) and run
[`forge services deploy`](#forge-services-deploy).

**Synopsis**

```text
forge services create [OPTIONS]
```

**Arguments and flags**

Without `--file`, `--environment`, `--name` and `--runtime` are required. With
`--file`, each of them is required only when the file lacks that field. A
missing one exits with `2` and names the flag.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--file <FILE>` | path, `@<path>` or `@-` | none | no | The [definition](#service-definition) as JSON; `@-` reads stdin. The flags below change its fields | `--file app.json` |
| `--environment <ENVIRONMENT>` | environment id or name | the file's `environment_id` | yes, without `--file` | The environment the service is created in | `--environment shop-prod` |
| `--name <NAME>` | string | the file's `name` | yes, without `--file` | The service's name: lower-case letters, digits and dashes, starting with a letter and not ending with a dash, at most 40 characters. Unique in the environment | `--name web` |
| `--runtime <RUNTIME>` | enum: `systemd`, `container` | the file's `runtime` | yes, without `--file` | What runs: `systemd` is a native systemd service from `--command`, `container` runs `--image` | `--runtime container` |
| `--image <IMAGE>` | string | none | for a container | The container image | `--image nginx:1.27` |
| `--command <COMMAND>` | string | none | for a systemd service | The command to run. For a container it replaces the image's command | `--command "python3 -m http.server 8080"` |
| `--port <PORT>` | `[IP:]HOST:CONTAINER[/tcp\|udp]`; repeatable | none | no | A container port mapping. Given at all, the flags replace the file's whole `ports` list; `--port ''` clears it | `--port 8080:80` |
| `--env <KEY=VALUE>` | `KEY=VALUE`; repeatable | none | no | A variable. `KEY` is letters, digits and `_` and does not start with a digit. The value may be empty and may contain `=`. Sets or replaces that variable and keeps the file's others. A variable the file already has keeps its sealed or plain choice. A new variable whose name contains `PASSWORD`, `PASSWD`, `PASSPHRASE`, `SECRET`, `TOKEN`, `KEY`, `PRIVATE` or `CREDENTIAL`, or is `PASS` or ends with `_PASS` (any case), is stored sealed, as in the console, and the command warns on stderr. Use `--secret-env` to keep the value off the command line | `--env MODE=prod` |
| `--plain-env <KEY=VALUE>` | `KEY=VALUE`; repeatable | none | no | A plain (readable) variable, even when its name looks like a secret's. Same rules for `KEY` and the value as `--env` | `--plain-env CACHE_KEY_PREFIX=shop` |
| `--secret-env <KEY[=@FILE]>` | `KEY` or `KEY=@<path>`; repeatable | none | no | A secret variable. See [Secret variables](#secret-variables) | `--secret-env API_TOKEN` |
| `--listen-port <LISTEN_PORT>` | integer, 1 to 65535 | none | no | The TCP port a native service listens on. Forge's default health check connects to it | `--listen-port 8080` |
| `--volume <VOLUME>` | `HOST_PATH:CONTAINER_PATH[:ro]` or `VOLUME_NAME:CONTAINER_PATH[:ro]`; repeatable | none | no | A container volume. Given at all, the flags replace the file's whole `volumes` list; `--volume ''` clears it. A read-only folder inside `/etc` is allowed as a privileged setting; see [Volumes](/docs/guides/services/#configuration-sections) | `--volume /srv/forge/apps/shop-prod/web/html:/usr/share/nginx/html:ro` |
| `--restart <BOOL>` | `true` or `false` | the server's default, `true` | no | Restart it when it stops. Sets the restart policy to `unless-stopped` (`true`) or `no` (`false`) | `--restart false` |
| `--restart-policy <POLICY>` | enum: `no`, `always`, `unless-stopped`, `on-failure` | none | no | When the service is restarted. Overrides `--restart` | `--restart-policy on-failure` |
| `--restart-max-attempts <N>` | integer, 0 to 1000 | none | no | With `on-failure` only: stop restarting after N restarts. `0` means no limit. Under any other policy the command exits with `2`. A stored count is cleared when you switch to another policy | `--restart-max-attempts 5` |
| `--stop-timeout <SECS>` | integer, 0 to 3600 | none | no | How long a container may take to stop before Docker kills it. `0` means Docker's 10 seconds. See [Stop a container cleanly](/docs/guides/services/#stop-a-container-cleanly) | `--stop-timeout 30` |
| `--cap-add <CAP>` | capability name; repeatable | none | no | A Linux capability to add (container only). Deploying then needs `stack.privileged`. Given at all, the flags replace the whole list | `--cap-add NET_ADMIN` |
| `--cap-drop <CAP>` | capability name or `ALL`; repeatable | none | no | A Linux capability to drop (container only) | `--cap-drop ALL` |
| `--dns <IP>` | IP address; repeatable | none | no | A DNS server for the container, at most 8 | `--dns 192.0.2.53` |
| `--tmpfs <PATH[:SIZE_MB]>` | container path with an optional size; repeatable | none | no | A tmpfs mount. Without a size, Docker's default applies | `--tmpfs /tmp:64` |
| `--init <BOOL>` | `true` or `false` | none | no | Run Docker's init as PID 1, which reaps zombie processes and forwards signals; `--init` alone means `true` | `--init` |
| `--network <NAME>` | Docker network name; repeatable | none | no | An existing Docker network on the node to connect the container to as well | `--network backend` |
| `--add-host <NAME:IP>` | `NAME:IPV4` or `NAME:host-gateway`; repeatable | none | no | A host name the container resolves (`extra_hosts`). `host-gateway` is the node itself. Given at all, the flags replace the whole list; `--add-host ''` clears it. `forge-node` already points at the node in every container | `--add-host db:host-gateway` |
| `--secret <ITEM[:TARGET]>` | vault item name with an optional path; repeatable | none | no | Mount credential vault item ITEM as a secret file at TARGET (default `/run/secrets/<ITEM>`; a relative TARGET goes under `/run/secrets`). Only the name is sent. Given at all, `--secret` and `--config` together replace the whole list. Referencing a new item needs a platform administrator with MFA: a signed-in session (`forge auth login`) or an elevated API key; a plain API key gets `403` | `--secret "DB password:db_password"` |
| `--config <ITEM[:TARGET]>` | vault item name with an optional absolute path; repeatable | none | no | Mount credential vault item ITEM as a config file (mode `0444`) at TARGET (default `/<ITEM>`). The last `:` separates the target | `--config "api-config:/etc/api/app.conf"` |
| `--console-port <PORT>` | integer, 0 to 65535 | none | no | The port of the service's web console, for **Open console** on the service page (a container: the published host port). `0` removes the link | `--console-port 9001` |
| `--console-path <PATH>` | path starting with `/` | `/` | no | The path of the console page. Without `--console-port`, the service must already have a console link | `--console-path /admin` |
| `--console-scheme <SCHEME>` | enum: `http`, `https` | `http` | no | The scheme of the console URL | `--console-scheme https` |
| `--inject-log-key <BOOL>` | `true` or `false` | `false` | no | Have Forge make a managed log ingest key and put it into the environment at each deploy, as `FORGE_LOG_KEY` and in `OTEL_EXPORTER_OTLP_HEADERS` (`Authorization=Bearer%20<key>`, the space URL-encoded as the OpenTelemetry spec reads it). A variable of the same name that you set wins. See [Send and search service logs](/docs/guides/application-logs/#2-give-the-key-and-the-url-to-the-service) | `--inject-log-key true` |
| `--collect-logs <BOOL>` | `true` or `false` | `false` | no | Have the service's nodes collect its console output (container output or systemd journal) and its log files into Logs. See [Container log collection](/docs/concepts/container-logs/#choose-which-services-are-collected) | `--collect-logs true` |
| `--log-file <PATH>` | absolute path, `*` and `?` in the file name only; repeatable | none | no | A log file the node tails into Logs (source `file`). At most 16 patterns of up to 512 characters, no `..`. The node reads only files inside `/srv/forge/apps/<environment>/<service>` or the host side of one of the service's bind mounts. Given at all, the flags replace the whole list. See [Collect log files](/docs/guides/application-logs/#collect-log-files) | `--log-file /srv/forge/apps/lab/api/logs/*.log` |
| `--yes` | flag | off | no | Accepted for symmetry with `update` and `deploy`. `create` changes nothing that runs, so it never asks | `--yes` |

**Examples**

```sh
# A container service
forge services create --environment lab --name web --runtime container --image nginx:1.27 --port 8080:80
# A systemd service with an environment variable
forge services create --environment lab --name api --runtime systemd --command "python3 -m http.server 8080" --listen-port 8080 --env PORT=8080
# From a JSON definition
forge services create --environment lab --file service.json
# A container that mounts a vault item as /run/secrets/db_password
forge services create --environment lab --name api --runtime container --image registry.example/api:2 --secret "DB password:db_password"
# A container with a web console on port 9001, served over HTTPS at /admin
forge services create --environment lab --name minio --runtime container --image minio/minio:RELEASE.2025-04-22T22-12-26Z --port 9001:9001 --console-port 9001 --console-path /admin --console-scheme https
# A container that gets a managed log key in FORGE_LOG_KEY and OTEL_EXPORTER_OTLP_HEADERS
forge services create --environment lab --name api --runtime container --image registry.example/api:2 --inject-log-key true
# A native service whose log files the node tails into Logs
forge services create --environment lab --name api --runtime systemd --command "python3 app.py" --log-file '/srv/forge/apps/lab/api/logs/*.log'
# A container that reaches PostgreSQL on its node as `db`
forge services create --environment lab --name api --runtime container --image registry.example/api:2 --add-host db:host-gateway --env DATABASE_HOST=db --yes
# A variable whose name looks secret, kept readable
forge services create --environment lab --name web --runtime container --image nginx:1.27 --plain-env CACHE_KEY_PREFIX=shop
```

A new variable that `--env` seals because of its name prints a warning on
stderr:

```text
warning: `API_KEY` looks like a secret and is stored sealed; use --plain-env API_KEY=… to keep it readable
```

Fields without a flag need `--file`: `working_dir`, `env_files`,
`dependencies`, `cpu_millis`, `memory_mb`, `entrypoint`, `user`, `hostname`,
`labels`, `healthcheck`, `stop_timeout_secs`, `read_only`,
`log_max_mb`, `ulimits`, `sysctls` and `devices`. See
[Service definition](#service-definition).

#### Secret variables

`--secret-env` never takes the value from the command line, so the value
stays out of your shell history and the process list.

| Form | Where the value comes from |
| --- | --- |
| `--secret-env KEY` (one such key) | All of stdin, without its trailing line breaks (`\n` and `\r\n`). When stdin starts with `KEY=`, that prefix is removed and the command warns |
| `--secret-env KEY` (several such keys) | One `KEY=VALUE` line per key on stdin |
| `--secret-env KEY=@<path>` | The file, without its trailing line breaks |
| `--secret-env KEY=@-` | Stdin, as for `KEY` |

So `echo "API_TOKEN=<value>" | forge services update <service> --secret-env API_TOKEN`
stores `<value>`, and prints:

```text
warning: the value piped for secret `API_TOKEN` started with `API_TOKEN=`; that prefix was removed
```

Only the exact key followed by `=` is removed: `API_TOKENX=1` piped for
`API_TOKEN` is stored as it is.

A value may not be empty and may not contain a line break.

:::caution
`--secret-env KEY=value` is refused with exit `2`
(`secret_on_command_line`); the value is not sent anywhere. `--file @-` and
a `--secret-env KEY` that reads stdin cannot be combined (exit `2`): give
the secret as `KEY=@<path>`. The server seals a secret value and never
returns it in a read; `forge services show` prints `KEY=(secret)`. An
administrator can read it back with
[`forge services reveal-env`](#forge-services-reveal-env).
:::

**Examples**

```sh
# A container with a published port and a variable
forge services create --environment shop-prod --name web --runtime container \
  --image nginx:1.27 --port 8080:80 --env MODE=prod

# A native service with the port it listens on
forge services create --environment shop-prod --name api --runtime systemd \
  --command "python3 -m http.server 8080" --listen-port 8080

# A secret from stdin: all of stdin is the value
printf '%s' "$TOKEN" | forge services create --environment shop-prod --name worker \
  --runtime systemd --command "/srv/forge/apps/shop-prod/worker/run" --secret-env API_TOKEN

# A secret from a file
forge services create --environment shop-prod --name worker --runtime systemd \
  --command "/srv/forge/apps/shop-prod/worker/run" --secret-env API_TOKEN=@token.txt

# Two secrets from stdin, one KEY=VALUE line each
printf 'DB_PASSWORD=%s\nAPI_TOKEN=%s\n' "$DB_PASSWORD" "$TOKEN" | forge services create \
  --environment shop-prod --name worker --runtime systemd \
  --command "/srv/forge/apps/shop-prod/worker/run" --secret-env DB_PASSWORD --secret-env API_TOKEN

# From a file
forge services create --file app.json

# From a file, in another environment and with another image
forge services create --file app.json --environment shop-uat --image nginx:1.28
```

**Output**

The new service record. Shape from the server's schema; not captured on
a live system. The table output prints the same record as a key/value list.

```json
{
  "result": {
    "id": "<service-id>",
    "workspace_id": "<workspace-id>",
    "environment_id": "<environment-id>",
    "name": "web",
    "runtime": "container",
    "spec": {
      "environment": "shop-prod",
      "image": "nginx:1.27",
      "ports": ["8080:80"],
      "restart": true,
      …
    },
    "env": [
      { "key": "MODE", "value": "prod", "secret": false },
      { "key": "API_TOKEN", "value": null, "secret": true }
    ],
    "created_by": { "id": "<user-id>", "type": "user" },
    "created_at": 1794590549602,
    "updated_at": 1794590549602
  },
  "schema": "forge.cli/v1"
}
```

Exit codes: `0` success; `2` a required flag is missing, a bad `--env` or
`--secret-env`, a secret value on the command line
(`secret_on_command_line`), the file is not valid JSON, the body does not
match the schema (`invalid_body`), or the server refuses the definition
(such as a container without an image); `3` not signed in; `4` no `deploy`;
`6` no such environment; `7` the name is taken in the environment.

**See also**: [`forge services place`](#forge-services-place),
[`forge services deploy`](#forge-services-deploy),
[`forge environments create`](/docs/reference/cli/tenants-environments/#forge-environments-create),
[Services](/docs/guides/services/).

### forge services update

Changes a service's definition. Running instances keep the old
definition until you run [`forge services deploy`](#forge-services-deploy). Asks
first unless you pass `--yes`. Needs `deploy` on the environment.

| You pass | What changes |
| --- | --- |
| Flags only | The CLI reads the stored definition and changes only the fields the flags name. Everything else stays, including stored secrets and the health policy |
| `--file` | The file replaces the whole definition. A field the file leaves out goes back to its default; a secret variable listed without a value keeps its stored value |
| `--file` and `--merge` | The file changes only the fields it names. Top-level fields are replaced; `env` entries are set by `key`, and the other stored variables stay. A `version` in the file is ignored, so the stored version still guards against a concurrent save |
| `--file` and flags | The file replaces (or, with `--merge`, changes) the definition, then the flags change its fields |

The CLI sends back the version of the service it read. If someone else
saved the service in between, the server refuses the update with `409`
(`this service changed since you opened it`) and nothing changes. Run the
command again to apply your change on top of theirs.

Pass at least one of `--file`, a definition flag or `--unset-env`; otherwise
the command exits with `2`. The name and the environment of a service
cannot be changed.

**Synopsis**

```text
forge services update [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `web` |
| `--file <FILE>` | path, `@<path>` or `@-` | none | no | A full [definition](#service-definition) as JSON; `@-` reads stdin. It replaces the stored one | `--file app.json` |
| `--merge` | flag; needs `--file` | off | no | Change only the fields the file names and keep the rest of the stored definition. The file must be a JSON object (exit `2` otherwise); its `env` must be a list of `{key, value, secret}` | `--file patch.json --merge` |
| `--runtime <RUNTIME>` | enum: `systemd`, `container` | keep | no | What runs | `--runtime container` |
| `--image <IMAGE>` | string | keep | no | The container image | `--image nginx:1.28` |
| `--command <COMMAND>` | string | keep | no | The command to run. For a container it replaces the image's command | `--command "node server.js"` |
| `--port <PORT>` | `[IP:]HOST:CONTAINER[/tcp\|udp]`; repeatable | keep | no | Container port mappings. Given at all, the flags replace the whole list; `--port ''` clears it | `--port 8080:80 --port 8443:443` |
| `--env <KEY=VALUE>` | `KEY=VALUE`; repeatable | keep | no | Sets or replaces one variable and keeps the others. A stored variable keeps its sealed or plain choice. A new variable whose name contains `PASSWORD`, `PASSWD`, `PASSPHRASE`, `SECRET`, `TOKEN`, `KEY`, `PRIVATE` or `CREDENTIAL`, or is `PASS` or ends with `_PASS`, is sealed, with a warning on stderr | `--env MODE=uat` |
| `--plain-env <KEY=VALUE>` | `KEY=VALUE`; repeatable | keep | no | Sets or replaces one variable and stores it plain (readable), even when its name looks like a secret's or it was sealed | `--plain-env CACHE_KEY_PREFIX=shop` |
| `--secret-env <KEY[=@FILE]>` | `KEY` or `KEY=@<path>`; repeatable | keep | no | Sets or replaces one secret variable; the value comes from stdin or a file, never from the command line. See [Secret variables](#secret-variables) | `--secret-env API_TOKEN=@token.txt` |
| `--unset-env <KEY>` | variable name; repeatable | none | no | Removes one variable. Exits with `2` when the service has no such variable | `--unset-env OLD_FLAG` |
| `--listen-port <LISTEN_PORT>` | integer, 1 to 65535 | keep | no | The TCP port a native service listens on | `--listen-port 8080` |
| `--volume <VOLUME>` | `HOST_PATH:CONTAINER_PATH[:ro]` or `VOLUME_NAME:CONTAINER_PATH[:ro]`; repeatable | keep | no | Container volumes. Given at all, the flags replace the whole list; `--volume ''` clears it | `--volume /srv/data:/data` |
| `--restart <BOOL>` | `true` or `false` | keep | no | Restart it when it stops. Replaces a stored restart policy with `unless-stopped` (`true`) or `no` (`false`) | `--restart false` |
| `--restart-policy <POLICY>` | enum: `no`, `always`, `unless-stopped`, `on-failure` | keep | no | When the service is restarted. Overrides `--restart` | `--restart-policy on-failure` |
| `--restart-max-attempts <N>` | integer, 0 to 1000 | keep | no | With `on-failure` only: stop restarting after N restarts. `0` means no limit. Under any other policy the command exits with `2`. A stored count is cleared when you switch to another policy | `--restart-max-attempts 5` |
| `--stop-timeout <SECS>` | integer, 0 to 3600 | keep | no | How long a container may take to stop before Docker kills it. `0` means Docker's 10 seconds. See [Stop a container cleanly](/docs/guides/services/#stop-a-container-cleanly) | `--stop-timeout 30` |
| `--cap-add <CAP>` | capability name; repeatable | keep | no | A Linux capability to add (container only). Deploying then needs `stack.privileged`. Given at all, the flags replace the whole list; `--cap-add ''` clears it | `--cap-add NET_ADMIN` |
| `--cap-drop <CAP>` | capability name or `ALL`; repeatable | keep | no | A Linux capability to drop (container only). Given at all, the flags replace the whole list; `--cap-drop ''` clears it | `--cap-drop ALL` |
| `--dns <IP>` | IP address; repeatable | keep | no | A DNS server for the container, at most 8. Given at all, the flags replace the whole list; `--dns ''` clears it | `--dns 192.0.2.53` |
| `--tmpfs <PATH[:SIZE_MB]>` | container path with an optional size; repeatable | keep | no | A tmpfs mount. Without a size, Docker's default applies. Given at all, the flags replace the whole list; `--tmpfs ''` clears it | `--tmpfs /tmp:64` |
| `--init <BOOL>` | `true` or `false` | keep | no | Run Docker's init as PID 1, which reaps zombie processes and forwards signals; `--init` alone means `true` | `--init` |
| `--network <NAME>` | Docker network name; repeatable | keep | no | An existing Docker network on the node to connect the container to as well. Given at all, the flags replace the whole list; `--network ''` clears it | `--network backend` |
| `--add-host <NAME:IP>` | `NAME:IPV4` or `NAME:host-gateway`; repeatable | keep | no | A host name the container resolves. `host-gateway` is the node itself. Given at all, the flags replace the whole list; `--add-host ''` clears it. `forge-node` already points at the node | `--add-host db:host-gateway` |
| `--secret <ITEM[:TARGET]>` | vault item name with an optional path; repeatable | keep | no | Mount credential vault item ITEM as a secret file at TARGET (default `/run/secrets/<ITEM>`; a relative TARGET goes under `/run/secrets`). Only the name is sent. Given at all, `--secret` and `--config` together replace the whole list. Referencing a new item needs a platform administrator with MFA | `--secret "DB password:db_password"` |
| `--config <ITEM[:TARGET]>` | vault item name with an optional absolute path; repeatable | keep | no | Mount credential vault item ITEM as a config file (mode `0444`) at TARGET (default `/<ITEM>`). The last `:` separates the target | `--config "api-config:/etc/api/app.conf"` |
| `--console-port <PORT>` | integer, 0 to 65535 | keep | no | The port of the service's web console, for **Open console** on the service page. `0` removes the link | `--console-port 9001` |
| `--console-path <PATH>` | path starting with `/` | keep (`/` for a new link) | no | The path of the console page. Without `--console-port`, the service must already have a console link | `--console-path /admin` |
| `--console-scheme <SCHEME>` | enum: `http`, `https` | keep (`http` for a new link) | no | The scheme of the console URL | `--console-scheme https` |
| `--inject-log-key <BOOL>` | `true` or `false` | keep | no | Turn the managed log ingest key on or off. It reaches the nodes with the next deploy. Turning it off keeps the managed key; revoke it with [`log-keys revoke`](#forge-services-log-keys-revoke) | `--inject-log-key true` |
| `--collect-logs <BOOL>` | `true` or `false` | keep | no | Turn collection of the service's output and log files on or off. Applies within one heartbeat, without a deploy | `--collect-logs true` |
| `--log-file <PATH>` | absolute path, `*` and `?` in the file name only; repeatable | keep | no | A log file the node tails into Logs. Given at all, the flags replace the whole list; `--log-file ''` clears it. It reaches the nodes with the next deploy. The same rules as on `create` | `--log-file /srv/forge/apps/lab/api/logs/app.log` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only. It does not move the service | `--environment shop-prod` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

:::caution
`--secret-env KEY=value` is refused with exit `2`
(`secret_on_command_line`). `--file @-` and a `--secret-env KEY` that reads
stdin cannot be combined.
:::

**Examples**

```sh
# Mount another vault item; the given --secret/--config flags replace the list
forge services update api --environment lab --secret "DB password:db_password" --config "api-config:/etc/api/app.conf"
# A new image; ports, volumes and variables stay
forge services update web --image nginx:1.28 --yes && forge services deploy web --wait --yes

# Change one variable and remove another
forge services update web --env MODE=uat --unset-env OLD_FLAG --yes

# Replace the port list
forge services update web --port 8080:80 --port 8443:443 --yes

# Rotate a secret from stdin
printf '%s' "$TOKEN" | forge services update web --secret-env API_TOKEN --yes

# Replace the whole definition from a file
forge services update web --file app.json --yes

# Change only the image and one variable from a file; everything else stays
cat > patch.json <<'EOF'
{ "image": "nginx:1.28", "env": [{ "key": "MODE", "value": "uat", "secret": false }] }
EOF
forge services update web --file patch.json --merge --yes

# Remove every published port and every extra host
forge services update web --port '' --add-host '' --yes

# Store a variable plain although its name looks secret
forge services update web --plain-env CACHE_KEY_PREFIX=shop --yes

# Add an Open console link at https://<address>:9001/admin
forge services update minio --console-port 9001 --console-path /admin --console-scheme https --yes

# Remove the console link
forge services update minio --console-port 0 --yes

# Inject a managed log key from the next deploy on
forge services update api --inject-log-key true --yes && forge services deploy api --wait --yes

# Tail two log files from the next deploy on (replaces the list)
forge services update api --log-file '/srv/forge/apps/lab/api/logs/*.log' --log-file /srv/forge/apps/lab/api/data/audit.log --yes && forge services deploy api --wait --yes

# Stop tailing log files
forge services update api --log-file '' --yes && forge services deploy api --wait --yes
```

**Output**

The updated service record, in the shape shown under
[`forge services create`](#forge-services-create): a key/value list, or the record
under `result` with `-o json`.

With `--merge`, the prompt says `Change the definition of service …`
instead of `Replace …`.

Exit codes: `0` success; `1` you did not answer `yes`; `2` nothing to change
(no `--file`, definition flag or `--unset-env`), `--merge` without `--file`
or with a file that is not a JSON object, `--unset-env` names a
variable the service does not have, a bad `--env` or `--secret-env`, a
secret value on the command line (`secret_on_command_line`), an invalid file
or definition (`invalid_body`), an ambiguous name, or no `--yes` where no
prompt is possible; `3` not signed in; `4` no `deploy`; `6` no such
service; `7` the service belongs to a Compose stack.

**See also**: [`forge services deploy`](#forge-services-deploy),
[`forge services show`](#forge-services-show).

### forge services place

Sets the nodes the service is placed on, each as an active or a standby
instance. The list replaces the current placement
(`PUT /api/v1/services/{id}/instances`): a node left out is dropped when
nothing was deployed there yet; a deployed instance must be taken off with
[`forge services remove`](#forge-services-remove) first (exit `7`). Placing does not
deploy; run `forge services deploy` next. Asks first unless you pass `--yes`.
Needs `deploy` on the environment and `server.manage` on each node.

For each Docker network or address the service names and a node does not have,
a warning is printed on stderr. A deploy is refused until the node has it.

An ingress endpoint that targets the service sends traffic to active
instances and uses standby instances only when every active one is down.
See [Run on several nodes](/docs/guides/services/#run-on-several-nodes).

**Synopsis**

```text
forge services place [OPTIONS] --node <NODE[:ROLE]> <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `web` |
| `--node <NODE[:ROLE]>` | `<node>`, `<node>:active` or `<node>:standby`; repeatable. `<node>` is a node id, host name or display name | role: `active`, or `standby` with `--standby` | yes | Every node the service should be on, with its role. Another role exits with `2` | `--node lab-b:active --node lab-c:standby` |
| `--standby` | flag | off | no | The role of nodes given without one becomes `standby` instead of `active` | `--standby` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment shop-prod` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

**Examples**

```sh
# Two active instances
forge services place web --node lab-b --node lab-c --yes

# One active instance and one standby
forge services place web --node lab-b:active --node lab-c:standby --yes

# The same with --standby as the default role
forge services place web --node lab-b:active --node lab-c --standby --yes
```

**Output**

```text
NODE   ROLE     STATUS   STATE  ERROR
lab-b  active   pending  -      -
lab-c  standby  pending  -      -
```

With `-o json`, `result` is the list of instances, in the shape of
`instances` under [`forge services show`](#forge-services-show):

```json
{
  "result": [
    { "service_id": "<service-id>", "server_id": "<node-id>", "role": "active", "status": "pending", "state": null, "last_job_id": null, "last_error": null, "updated_at": 1794590549602 },
    { "service_id": "<service-id>", "server_id": "<node-id>", "role": "standby", "status": "pending", "state": null, "last_job_id": null, "last_error": null, "updated_at": 1794590549602 }
  ],
  "schema": "forge.cli/v1"
}
```

Exit codes: `0` success; `1` you did not answer `yes`; `2` a role other than
`active` or `standby`, an ambiguous name or no `--yes` without a terminal;
`3` not signed in; `4` no `deploy` or `server.manage`; `6` no such
service or node; `7` a deployed instance would be dropped, or the
service belongs to a Compose stack.

**See also**: [`forge services deploy`](#forge-services-deploy),
[`forge services remove`](#forge-services-remove).

### forge services traffic

Shows or sets what the service's endpoints do with a copy whose health checks
fail (`PUT /api/v1/services/{id}/traffic`). With `take-out` it gets no requests
until its checks pass again; when every copy fails, all of them keep getting
requests. See
[Take unhealthy replicas out](/docs/guides/services/#take-unhealthy-replicas-out).
Showing needs `view`, setting needs `deploy` on the service.

**Synopsis**

```text
forge services traffic [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `web` |
| `--unhealthy <UNHEALTHY>` | `take-out` or `keep` | show the setting | no | What happens to an unhealthy copy. A new service starts with `keep` | `--unhealthy take-out` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment shop-prod` |

**Examples**

```sh
# Show the setting and the copies that are out
forge services traffic web

# Take unhealthy copies out from now on
forge services traffic web --unhealthy take-out
```

**Output**

```text
$ forge services traffic web
Unhealthy copies get no requests. Out now: lab-b
```

```json
$ forge -o json services traffic web
{
  "result": {
    "take_out_unhealthy": true,
    "taken_out": [{ "server_id": "<node-id>", "since": 1794590549602 }]
  },
  "schema": "forge.cli/v1"
}
```

Exit codes: `0` success; `2` an ambiguous name; `3` not signed in; `4` no
`deploy` on the service; `6` no such service.

**See also**: [`forge services health`](#forge-services-health),
[`forge services set-health`](#forge-services-set-health).

### forge services adopt

Reads a running container on a node into a new `container` service and
records an instance on that node, deployed and running
(`POST /api/v1/services/adopt`). The container is not recreated or
restarted. Until the first deploy, `action` and `logs` act on the adopted
container; the first deploy replaces it with the normal
`forge-app-<environment>-<service>` container. Needs `deploy` on the
environment, and `server.manage` and `container.inspect_env` (MFA) on the
node. Linux nodes with Docker only. See
[Adopt a container as a service](/docs/guides/adopt-container/).

With `--unit`, it adopts an existing systemd unit instead, such as the
`postgresql.service` of an App Store package, as a native (`systemd`)
service. Forge reads only the unit's state. Afterwards `start`, `stop`,
`restart`, `status` and `logs` act on that unit, and the default health check
reads it. Forge never deploys over the unit: a deploy answers `409`.
Removing the service leaves the unit as it is. Needs `deploy` on the
environment and `server.manage` on the node. Linux nodes with systemd only.

**Synopsis**

```text
forge services adopt [OPTIONS] --environment <ENVIRONMENT> --node <NODE> <CONTAINER>
forge services adopt [OPTIONS] --environment <ENVIRONMENT> --node <NODE> --unit <UNIT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<container>` | string | — | yes, unless `--unit` | The container name on the node. Names starting with `forge-app-` are refused | `legacy-api` |
| `--unit <UNIT>` | systemd unit name | — | no | Adopt this existing systemd unit instead of a container. `.service` is added when missing; `forge-…` units are refused | `--unit postgresql.service` |
| `--listen-port <LISTEN_PORT>` | integer (TCP port) | none | no | With `--unit`: the port the unit listens on, so the default health check also connects to it | `--listen-port 5432` |
| `--environment <ENVIRONMENT>` | environment id or name | — | yes | The environment the service is created in | `--environment shop-prod` |
| `--node <NODE>` | node id, host name or display name | — | yes | The node the container runs on | `--node lab-b` |
| `--name <NAME>` | string | the container name | no | The service name | `--name api` |

**Examples**

```sh
# Adopt a container under its own name
forge services adopt --environment shop-prod --node lab-b legacy-api

# Adopt it under another service name and print the result as JSON
forge -o json services adopt --environment shop-prod --node lab-b --name api legacy-api

# Adopt the PostgreSQL unit an App Store install created
forge services adopt --environment shop-prod --node lab-b --unit postgresql.service --listen-port 5432
```

**Output**

With `-o json`, `result` is `{service, instance}`: the new service, in the
shape of [`forge services show`](#forge-services-show), and its instance on
the node.

Exit codes: `0` adopted; `2` an invalid or ambiguous name, a `forge-app-…`
container (already a service) or a host-network container; `3` not signed
in; `4` no `deploy`, `server.manage` or `container.inspect_env`; `5` an
MFA-verified session is needed; `6` no such environment or node; `7` the
node cannot read the container (offline, or no such container), a service
of that name exists, the container is already adopted, or the node's agent
is too old (`agent_update_required`).

**See also**: [`forge services deploy`](#forge-services-deploy),
[`forge services export`](#forge-services-export).

### forge services logs

Prints the last `--tail` log lines of the service on one node (the
systemd journal for a systemd service, Docker logs for a container). With
`--follow` it keeps printing new lines until you press Ctrl+C: each segment
runs about 50 seconds on the node and the next one continues where it
stopped, so following survives restarts. Needs `view` on the environment.

**Synopsis**

```text
forge services logs [OPTIONS] --node <NODE> <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `xcweb` |
| `--node <NODE>` | node id, host name or display name | — | yes | The instance's node | `--node lab-b` |
| `--tail <N>` | integer, 0–5000 | `200` | no | Lines to print first | `--tail 50` |
| `--follow` | flag | off | no | Keep printing new lines (Ctrl+C stops). With `-o json`, one segment | `--follow` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab-test` |

**Examples**

```sh
forge services logs xcweb --node lab-b --tail 50
forge services logs xcweb --node lab-b --follow
```

**Output**

The log lines as plain text. With `-o json`, the action result
`{job_id, status, result}`.

Exit codes: `0` success; `3` not signed in; `4` no `view`; `6` no such
service, or it is not placed on the node; `10` the node could not read
the logs.

### forge services remove

Takes the service off one node: stops it there and removes its unit or
container. The folder and the data stay, and for a service that is no container
also its system account; the command says so. Before it runs, it shows the service's name and asks you to type it, also when you passed an id; `--yes` cannot
skip this (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).
Needs `deploy` on the environment.

**Synopsis**

```text
forge services remove [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `xcweb` |
| `--node <NODE>` | node id, host name or display name | the service's only node | no | The node to take it off. Needed when the service runs on more than one node; the error then lists their names | `--node lab-c` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab-test` |

**Examples**

```sh
# Take xcweb off lab-c; type `xcweb` when asked
forge services remove xcweb --node lab-c
```

**Output**

The action result as a key/value list (`job_id`, `status`). The server waits
up to 25 seconds; `status: running` means the job continues (follow it with
`forge jobs watch <job_id>`).

Exit codes: `0` success; `1` the text you typed did not match
(`cancelled`); `2` no terminal to confirm on (`confirmation_needs_terminal`); `3` not signed in; `4`
no `deploy`; `6` not placed on the node; `10` the removal failed.

### forge services files ls

Lists a folder of the service's app root on every node it is placed on,
or on `--node`. The CLI looks up the app root on each node (no root id
needed) and prints `== <node>` before each node's listing. Needs `file.read`
on the app root.

**Synopsis**

```text
forge services files [--node <NODE>]... <SERVICE> ls [PATH] [-a]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service (before `ls`) | `xcweb` |
| `--node <NODE>` | node id, host name or display name; repeatable | every node it is placed on | no | Only these nodes (before `ls`) | `--node lab-b` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only (before `ls`) | `--environment lab-test` |
| `<path>` | path in the app root | `/` | no | The folder | `/site` |
| `--all`, `-a` | flag | off | no | Include hidden entries | `-a` |

**Examples**

```sh
forge services files xcweb ls /site
```

**Output**

The same table as [`forge nodes files ls`](/docs/reference/cli/nodes-files/#forge-nodes-files-ls), once per node.

Exit codes: `0` every node succeeded; `1` a node failed or has no app root
for the service (the message names each node, code `partial_failure`);
`2` the service is placed on no node; `3` not signed in; `6` no such
service.

### forge services files upload

Uploads one local file to the same path in the app root on every node the
service is placed on (or `--node`), with the checks of
[`forge nodes files upload`](/docs/reference/cli/nodes-files/#forge-nodes-files-upload).
Use it for deploys from CI. Needs `file.write` on the app root, with an
MFA-verified session.

**Synopsis**

```text
forge services files [--node <NODE>]... <SERVICE> upload [--overwrite] <LOCAL> <REMOTE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service (before `upload`) | `xcweb` |
| `--node <NODE>` | node id, host name or display name; repeatable | every node it is placed on | no | Only these nodes | `--node lab-b` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab-test` |
| `<local>` | local path | — | yes | The file to send | `./xcweb.zip` |
| `<remote>` | path in the app root | — | yes | Where it goes | `/xcweb.zip` |
| `--overwrite` | flag | off | no | Replace an existing file | `--overwrite` |

**Examples**

```sh
forge services files xcweb upload ./xcweb.zip /xcweb.zip --overwrite
forge services files xcweb extract /xcweb.zip /site-new
```

**Output**

The upload result of each node, as in `forge nodes files upload`.

Exit codes: as for [`forge services files ls`](#forge-services-files-ls).

### forge services files extract

Unpacks an archive that is already in the app root into a new folder on
every node (or `--node`), as
[`forge nodes files extract`](/docs/reference/cli/nodes-files/#forge-nodes-files-extract)
does. Needs `file.write` on the app root, with an MFA-verified session.

**Synopsis**

```text
forge services files [--node <NODE>]... <SERVICE> extract <ARCHIVE> <DEST>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service (before `extract`) | `xcweb` |
| `--node <NODE>` | node id, host name or display name; repeatable | every node it is placed on | no | Only these nodes | `--node lab-b` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab-test` |
| `<archive>` | path in the app root | — | yes | The `.zip` or `.tar.gz` to unpack | `/xcweb.zip` |
| `<dest>` | path in the app root | — | yes | A new folder (or an existing one with `--replace`) | `/site-new` |
| `--replace` | flag | off | no | Replace an existing folder atomically (needs `file.delete`) | `--replace` |

**Examples**

```sh
forge services files xcweb extract /xcweb.zip /site-new
```

**Output**

Each node's extract result (`entries`, `bytes`).

Exit codes: as for [`forge services files ls`](#forge-services-files-ls).

### forge services files mkdir

Creates a folder in the app root on every node (or `--node`). Needs
`file.write` on the app root, with an MFA-verified session.

**Synopsis**

```text
forge services files [--node <NODE>]... <SERVICE> mkdir [-p] <PATH>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service (before `mkdir`) | `xcweb` |
| `--node <NODE>` | node id, host name or display name; repeatable | every node it is placed on | no | Only these nodes | `--node lab-b` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment lab-test` |
| `<path>` | path in the app root | — | yes | The folder to create | `/site/assets` |
| `--parents`, `-p` | flag | off | no | Create missing parent folders too | `-p` |

**Examples**

```sh
forge services files xcweb mkdir -p /site/assets
```

**Output**

Each node's result, as in `forge nodes files mkdir`.

Exit codes: as for [`forge services files ls`](#forge-services-files-ls).

## Log ingest keys

A service sends structured logs with an ingest key (`flk_…`). See
[Send and search service logs](/docs/guides/application-logs/); to search
the events, use [`forge logs`](/docs/reference/cli/logs/).

### forge services log-keys list

Lists the service's ingest keys (`GET /api/v1/services/{id}/log-keys`).
Tokens are never listed. Needs `log.manage` on the service.

**Synopsis**

```text
forge services log-keys list [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `api` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment shop-prod` |

**Examples**

```sh
forge services log-keys list api --environment shop-prod
```

**Output**

```text
ID                                    NAME        PREFIX      CREATED                  LAST USED
01900000-0000-7000-8000-000000000021  production  flk_3kq9Zx  2026-11-29 09:14:02 UTC  2026-11-29 10:02:11 UTC
```

`LAST USED` counts events sent to the server and to a node. A use on a node
shows after the node has uploaded the events, usually within a minute.

`-o json` prints the [key objects](/docs/reference/rest-api/#key-object).
A service without keys prints `no rows`. The key Forge makes for a service
with `--inject-log-key true` is named `managed by Forge`, and has
`"managed": true` in `-o json`.

Exit codes: `0` success; `3` not signed in; `4` no `log.manage`; `6` no
such service.

### forge services log-keys create

Creates an ingest key (`POST /api/v1/services/{id}/log-keys`) and prints
its token on stdout, so you can pipe it into a secret store. Needs
`log.manage` on the service. Audited as `service.log_key.create`.

**Synopsis**

```text
forge services log-keys create [OPTIONS] --name <NAME> <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `api` |
| `--name <NAME>` | string, 1–80 characters, no control characters | — | yes | A label that says where the key is used | `--name production` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment shop-prod` |

**Examples**

```sh
# Create a key and keep it in a shell variable, out of your history
FORGE_LOG_KEY="$(forge services log-keys create api --environment shop-prod --name production)"
```

**Output**

The token alone (`flk_…`) on one line. `-o json` prints `{key, token}`.
Forge keeps the token sealed; afterwards only
[`log-keys reveal`](#forge-services-log-keys-reveal) shows it again.

Exit codes: `0` success; `2` an invalid name; `3` not signed in; `4` no
`log.manage`; `6` no such service.

### forge services log-keys revoke

Revokes a key (`DELETE /api/v1/log-keys/{id}`). Apps that send with it get
`401` from then on. Before it runs, it asks you to type the key id as you gave it; `--yes` cannot
skip this (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)). Needs `log.manage`
on the key's service. Audited as `service.log_key.revoke`.

Revoking the managed key of a service with `inject_log_key` rotates it:
the next deploy makes a new managed key and puts it into the service's
environment. Until then the service's events are refused.

**Synopsis**

```text
forge services log-keys revoke [OPTIONS] <KEY>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<key>` | key id | — | yes | The key's `ID` from `log-keys list` | `<key-id>` |

**Examples**

```sh
# Type the key id when asked
forge services log-keys revoke <key-id>
```

Exit codes: `0` revoked; `1` the text you typed did not match (`cancelled`);
`2` no terminal to confirm on (`confirmation_needs_terminal`); `3` not
signed in; `4` no `log.manage`; `6` no such key.

### forge services log-keys reveal

Prints a key's token again (`POST /api/v1/log-keys/{id}/reveal`). Needs
`secret.read` on the service's environment (`platform_admin` or
`workspace_admin`) and an MFA-verified session, and is refused with an API
key. Every reveal and every refusal is
audited as `service.log_key.reveal`, never with the token.

Keys created before Forge kept tokens sealed cannot be revealed (exit `7`):
create a new key, switch the app to it, and revoke the old one.

**Synopsis**

```text
forge services log-keys reveal [OPTIONS] <KEY>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<key>` | key id | — | yes | The key's `ID` from `log-keys list` | `<key-id>` |

**Examples**

```sh
forge services log-keys reveal <key-id>
```

**Output**

The token alone on one line. `-o json` prints `{id, token}`.

Exit codes: `0` success; `3` not signed in; `4` no `secret.read`, or the
command ran with an API key; `5` an MFA-verified session is needed; `6` no
such key; `7` the key was created before tokens were sealed.

## Sealed variables

### forge services reveal-env

Prints the stored value of one of the service's variables
(`POST /api/v1/services/{id}/env/{key}/reveal`). For a secret variable
the server opens its sealed value; a plain variable returns its value.
Needs `secret.read` on the service's environment (`platform_admin` or
`workspace_admin`) and an MFA-verified session, and is refused with an API
key. Every reveal and every refusal is audited as `service.env_reveal`
with the service and variable name, never the value.

**Synopsis**

```text
forge services reveal-env [OPTIONS] <SERVICE> <KEY>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `worker` |
| `<key>` | string | — | yes | The variable's name, as stored (case-sensitive) | `DB_PASSWORD` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment shop-prod` |

**Examples**

```sh
# Copy a stored password into a variable without echoing it
DB_PASSWORD="$(forge services reveal-env worker DB_PASSWORD --environment shop-prod)"
```

**Output**

The value alone on one line. `-o json` prints `{key, value}`.

:::caution
The value lands on your terminal or in your shell. Do not run the command
in a recorded session, and clear variables that hold the value when you
are done.
:::

Exit codes: `0` success; `3` not signed in; `4` no `secret.read`, or the
command ran with an API key; `5` an MFA-verified session is needed; `6` no
such service, or the service has no such variable.

## Services files

These commands read and write a Compose / Swarm format services file. Each
entry under `services:` becomes one Forge service. The keys are listed in
the [services file reference](/docs/reference/services-yaml/); the
walkthrough is [Run services from a Compose file](/docs/guides/services-from-compose/).

### forge services plan

Shows what applying the file would create, change, move and remove.
Changes nothing. `env_file` entries are read relative to the file and
inlined into `environment`.

**Synopsis**

```text
forge services plan [OPTIONS] --environment <ENVIRONMENT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--file <FILE>`, `-f` | path | `compose.yaml` | no | The services file; `-` reads stdin | `-f compose.yaml` |
| `--environment <ENVIRONMENT>` | environment id or name | — | yes | Where the services run | `--environment prod` |
| `--no-prune` | flag | off | no | Keep services the file applied before and no longer lists | `--no-prune` |

**Examples**

```sh
# What would change in prod
forge services plan -f compose.yaml --environment prod
# The plan as JSON
forge services plan -f compose.yaml --environment prod -o json
```

**Output**

```text
Environment  prod (file `shop`)
  create     api                      on lab-a, lab-b; adds lab-a, lab-b
  unchanged  db                       on lab-c
```

Exit codes: `0` success; `1` the file or plan was refused (the message names
the key); `4` no `deploy`; `6` no such environment.

### forge services apply

Plans the file, asks, then applies it: services are created or changed,
placed and deployed (one copy per node), and services this file applied
before and no longer lists are removed. Services made in the console or by
another file are never removed.

**Synopsis**

```text
forge services apply [OPTIONS] --environment <ENVIRONMENT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--file <FILE>`, `-f` | path | `compose.yaml` | no | The services file; `-` reads stdin | `-f compose.yaml` |
| `--environment <ENVIRONMENT>` | environment id or name | — | yes | Where the services run | `--environment prod` |
| `--no-prune` | flag | off | no | Keep services the file applied before and no longer lists | `--no-prune` |
| `--wait` | flag | off | no | Wait for the deploy and remove jobs | `--wait` |
| `--wait-timeout-secs <WAIT_TIMEOUT_SECS>` | integer, seconds | `1800` | no | How long `--wait` waits | `--wait-timeout-secs 600` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

**Examples**

```sh
# Apply and wait for every deploy
forge services apply -f compose.yaml --environment prod --yes --wait
# Applying an unchanged file does nothing
forge services apply -f compose.yaml --environment prod --yes
```

**Output**

The plan, then the jobs it started (`JOB`, `KIND`, `STATUS`). When nothing
changes it prints `Nothing to do.`

Exit codes: `0` success; `1` refused, or you did not answer `yes`; `4` no
`deploy`, `server.manage` or `stack.privileged`, or the file mounts vault
items (`secrets:` / `configs:`) and you used a plain API key instead of a
signed-in session or an elevated API key; `5` privileged settings
need an MFA-verified session; `7` a service changed since the plan or is
managed by another file; `8` `--wait` timed out; `10` a job failed.

### forge services scale

Sets the number of nodes a replicated service runs on (one copy per node),
deploys it on the nodes it gains and removes it from the ones it loses.

**Synopsis**

```text
forge services scale [OPTIONS] <SERVICE> <REPLICAS>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The service | `api` |
| `<replicas>` | integer | — | yes | Nodes, 1 to 1000 | `3` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment prod` |
| `--wait` | flag | off | no | Wait for the jobs | `--wait` |
| `--wait-timeout-secs <WAIT_TIMEOUT_SECS>` | integer, seconds | `1800` | no | How long `--wait` waits | `--wait-timeout-secs 600` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

**Examples**

```sh
forge services scale api 3 --environment prod --yes --wait
```

Exit codes: `0` success; `1` refused (a global service, or too few eligible
nodes); `4` no `deploy` or `server.manage`; `6` no such service.

### forge services export

Prints a service, or with `--environment` and no name every container and
native service of the environment, as a services file. Secret variables
are never written.

**Synopsis**

```text
forge services export [OPTIONS] [SERVICE]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | no | The service | `api` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up here; alone, export the whole environment | `--environment prod` |

**Examples**

```sh
forge services export api --environment prod > api.yaml
forge services export --environment prod > compose.yaml
```

Exit codes: `0` success; `2` neither a service nor `--environment`; `4` no
`view`; `6` no such service.

### forge services convert-to-stack

Creates a [compose stack](/docs/reference/cli/stacks/) from a
single-container service (`POST /api/v1/services/{id}/convert-to-stack`).
The compose file has one service named after the stack, with the image,
ports, volumes and other container settings, and references every variable
as `${KEY}`. The values, sealed ones included, move into the stack's sealed
`.env` on the server, never through your terminal. The stack's first revision has the note
`converted from service <name>`. Nothing is deployed and
the service stays: deploy the stack, then remove and delete the service. It
asks first unless you pass `--yes`.

Needs `deploy` on the service and `stack.manage` on its environment. When
the service has sealed variables it also needs `secret.read` with an
MFA-verified session; an API key is refused, because anyone who manages the
stack can edit its `.env`. Native services, Swarm services and services
that mount credential vault files (`--secret`, `--config`) are refused.
Audited as `service.convert_to_stack` with the variable names, never the
values.

**Synopsis**

```text
forge services convert-to-stack [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The container service | `api` |
| `--name <NAME>` | stack name | the service's name | no | The new stack's name, unique in the environment | `--name api-stack` |
| `--node <NODE>` | node id, hostname or display name | the one node the service is placed on | when the service is on no node or on several | The node the stack is created on | `--node lab-b` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the service name up in this environment only. The stack is created in the service's environment | `--environment shop-prod` |
| `--dry-run` | flag | off | no | Print the compose file and the variable names; create nothing and do not ask. Needs only `deploy` on the service | `--dry-run` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

**Examples**

```sh
# Create the stack, deploy it, then retire the service
# (remove and delete ask you to type `api`)
forge services convert-to-stack api --environment shop-prod --yes
forge stacks deploy api --environment shop-prod --yes
forge services remove api --node lab-b
forge services delete api --environment shop-prod

# A service on two nodes: choose the stack's node
forge services convert-to-stack api --name api-stack --node lab-b --yes

# See the compose file and the variable names first
forge services convert-to-stack api --environment shop-prod --dry-run
```

**Output**

```text
$ forge services convert-to-stack api --environment shop-prod --yes
Stack api is created and not deployed. Deploy it with `forge stacks deploy api --yes`, then delete the service.
preview  {"blocked":false,"findings":[],"nodes":[…],"privileged":false,"services":[…]}
stack    {"deployed_revision":0,"id":"<stack-id>","name":"api","revision":1,…}
```

For example, the compose file for a service with a published port, the
default restart policy and two variables, one of them sealed:

```yaml
services:
  api:
    environment:
      API_KEY: ${API_KEY}
      MODE: ${MODE}
    image: ghcr.io/<org>/api:1.2
    ports:
    - 8080:8080
```

The stack's `.env` holds `API_KEY` and `MODE` with their values. The
compose file carries no `x-forge` extension and, of `deploy`, only the
resource limits.

With `--dry-run`, the compose file and the names, never the values:

```text
$ forge services convert-to-stack api --environment shop-prod --dry-run
# Stack api: compose file
services:
  api:
    environment:
      API_KEY: ${API_KEY}
      MODE: ${MODE}
    image: ghcr.io/<org>/api:1.2
    ports:
    - 8080:8080
# Variables (into the sealed .env): API_KEY, MODE
# Sealed on the service: API_KEY
```

With `-o json` and `--dry-run`, `result` is `{stack, compose, variables, sealed}`.

With `-o json`, `result` is `{ "stack": { … }, "preview": { … } }`, as for
[`forge stacks create`](/docs/reference/cli/stacks/#forge-stacks-create);
the stderr line is not printed. Shape from the server's schema; not
captured on a live system.

Exit codes: `0` success; `1` you did not answer `yes`; `2` an ambiguous
name, the service is on no node or several and `--node` is missing, a
native, Swarm or vault-file service, or no `--yes` where no prompt is
possible; `3` not signed in; `4` no `deploy`, `stack.manage` or
`secret.read`, or an API key for a service with sealed variables; `5`
`secret.read` needs an MFA-verified session; `6` no such service or node;
`7` a stack with that name exists.

**See also**: [Turn a service into a compose stack](/docs/guides/services/#turn-a-service-into-a-compose-stack),
[`forge stacks deploy`](/docs/reference/cli/stacks/#forge-stacks-deploy).

### forge services watch

Shows, sets or stops the watch that follows the service's image tag
(`/api/v1/services/{id}/watch`). With a watch, the server asks the
registry every `--every` minutes which digest the tag points at, and
deploys the service on its nodes when it changes. The first check only
records the digest. Deploys run as the person who set the watch, and
`deploy` is checked for them at every job step. With `--window`, a change
waits for the window. Without flags, the command shows the watch.

Only single-container services can watch a tag: not native services, not
Swarm services, not stacks, and not an image pinned to a digest. The
server asks only Docker Hub, `ghcr.io`, `quay.io`, `mcr.microsoft.com` and registries stored in
Forge (with their credential), over HTTPS. A service with privileged
settings redeploys only when an earlier deploy with MFA approved those
settings on each node; otherwise the change is held and audited as
`service.tag_watch.held`. That approval holds only while the definition
is unchanged except for the image tag. Once a deploy reported the digest
it pulled, the watch compares the registry with that, so a deploy by hand
counts, and it never deploys twice for the same digest. See
[Watched image tags](/docs/reference/rest-api/#watched-image-tags).

Showing needs `view` on the service; `--every` and `--off` need `deploy`
and ask first unless you pass `--yes`. Audited as `service.tag_watch.set`,
`service.tag_watch.off` and, for each redeploy, `service.tag_watch.redeploy`.

**Synopsis**

```text
forge services watch [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | service id or name | — | yes | The container service | `web` |
| `--every <MINUTES>` | integer, minutes, 5 to 1440 | none | no | Turn the watch on (or change it) with this interval between checks | `--every 15` |
| `--window <HH:MM-HH:MM>` | daily time range in UTC; needs `--every` | none (any time) | no | Redeploy only inside this window. A range that ends before it starts wraps past midnight | `--window 02:00-05:00` |
| `--off` | flag; not with `--every` or `--window` | off | no | Stop following the tag | `--off` |
| `--environment <ENVIRONMENT>` | environment id or name | — | no | Look the name up in this environment only | `--environment shop-prod` |
| `--yes` | flag | off | no | Skip the confirmation prompt of `--every` and `--off` | `--yes` |

**Examples**

```sh
# Check every 15 minutes; redeploy only between 02:00 and 05:00 UTC
forge services watch web --every 15 --window 02:00-05:00 --yes

# Show the watch: last digest, last check, last error
forge services watch web

# Stop following the tag
forge services watch web --off --yes
```

**Output**

```text
$ forge services watch web
by                {"id":"<user-id>","type":"user"}
checked_at        1794590549602
deployed_digest   sha256:<digest>
digest            sha256:<digest>
failures          0
interval_minutes  15
last_error        null
pending           false
result            unchanged
triggered         null
window            {"end":300,"start":120}
```

A service without a watch prints `null`. `--every` prints the stored
watch; `--off` prints nothing. With `-o json`, `result` is the watch object
or `null`:

```json
{
  "result": {
    "interval_minutes": 15,
    "window": { "start": 120, "end": 300 },
    "by": { "type": "user", "id": "<user-id>" },
    "digest": "sha256:<digest>",
    "checked_at": 1794590549602,
    "last_error": null,
    "pending": false,
    "deployed_digest": "sha256:<digest>",
    "triggered": null,
    "result": "unchanged",
    "failures": 0
  },
  "schema": "forge.cli/v1"
}
```

`window` is in minutes after midnight UTC. `result` is `unchanged`,
`redeployed`, `held` or `registry error`; `failures` counts failed
registry checks in a row (an alert template fires at `3`). `pending` is `true` while a
changed digest waits for the window or for an MFA-approved deploy;
`last_error` then says why. Shape from the server's schema; not captured
on a live system.

Exit codes: `0` success; `1` you did not answer `yes`; `2` an interval
outside 5 to 1440, a bad `--window`, `--window` without `--every`, `--off`
with `--every`, a service that cannot watch its tag, a registry Forge may
not ask (`… add <host> under Registries first`), an ambiguous name, or no
`--yes` where no prompt is possible; `3` not signed in; `4` no `view` or
`deploy`; `6` no such service.

**See also**: [Redeploy when an image tag moves](/docs/guides/services/#redeploy-when-an-image-tag-moves),
[`forge registries`](/docs/reference/cli/registries/).

## Service definition

`forge services create --file` and `forge services update --file` read the body of
[`POST /services`](/docs/reference/rest-api/#services) as JSON. `--file`
takes a path, `@<path>`, or `@-` to read from stdin. The CLI checks the body
against the server's schema and exits with `2` (`invalid_body`) on a
mismatch.

| Field | Type | Default | Flag | Description |
| --- | --- | --- | --- | --- |
| `environment_id` | environment id | — (required for create) | `--environment` | The environment. Ignored by `update` |
| `name` | string | — (required for create) | `--name` | Lower-case letters, digits and dashes, at most 40. Ignored by `update` |
| `runtime` | `systemd` or `container` | — (required) | `--runtime` | What runs |
| `command` | string | `""` | `--command` | One line. Required for a systemd service; for a container it replaces the image's command |
| `image` | string | `""` | `--image` | Required for a container |
| `ports` | list of strings | `[]` | `--port` | Container: `[IP:]HOST:CONTAINER[/tcp\|udp]`. `mesh` as `IP` is [each node's own cluster network address](/docs/guides/services/#publish-on-each-nodes-own-private-address). Host ports `5341/tcp`, `5514` and `12201` are reserved by the agent and refused ([why](/docs/guides/services/#host-ports-forge-reserves)) |
| `volumes` | list of strings | `[]` | `--volume` | Container: `HOST_PATH:CONTAINER_PATH[:ro]` (a host folder) or `VOLUME_NAME:CONTAINER_PATH[:ro]` (a named Docker volume, which never needs `stack.privileged`). A folder or file inside `/etc` is allowed only read-only, as a privileged setting. See [Configuration sections](/docs/guides/services/#configuration-sections) for which host paths need `stack.privileged` |
| `listen_port` | integer, 1 to 65535, or `null` | `null` | `--listen-port` | Native service only: the TCP port it listens on |
| `restart` | bool | `true` | `--restart` | Restart it when it stops |
| `env` | list of `{key, value, secret}` | `[]` | `--env`, `--plain-env`, `--secret-env`, `--unset-env` | Variables. `secret` defaults to `false`. In an update, a secret without a `value` keeps its stored value |
| `working_dir` | string | `""` | none | Systemd service: the working directory |
| `env_files` | list of package ids | `[]` | none | Installed App Store packages whose `/etc/forge/pkgs/<package>.env` is loaded first |
| `dependencies` | list of `{package, version, params}` | `[]` | none | Runtimes the service needs, at most 10. `forge services deploy` installs the missing ones |
| `cpu_millis` | integer | `0` (no limit) | none | CPU limit in thousandths of a core |
| `memory_mb` | integer | `0` (no limit) | none | Memory limit in MB |
| `entrypoint` | string | `""` | none | Container only |
| `user` | string | `""` | none | Container only: a name, `uid` or `uid:gid` |
| `hostname` | string | `""` | none | Container only: letters, digits and dashes |
| `labels` | list of `[key, value]` pairs | `[]` | none | Container only, at most 50. `forge.*` is reserved |
| `extra_hosts` | list of `name:ipv4` or `name:host-gateway` | `[]` | `--add-host` | Container only: extra `/etc/hosts` entries. `host-gateway` is the node itself (Docker's bridge gateway). Every container also gets `forge-node:host-gateway` unless it sets `forge-node` itself |
| `healthcheck` | `{command, interval_secs, timeout_secs, retries, start_period_secs, start_interval_secs}` or `null` | `null` | none | Container only: Docker `HEALTHCHECK`. Defaults: every 30 s, timeout 5 s, 3 retries, start period 0. `start_interval_secs`: time between checks until the first passes, 2 s when it is absent; a node with an older agent refuses it |
| `stop_timeout_secs` | integer, seconds | `0` (not set) | `--stop-timeout` | Container only: how long the app may take to stop before Docker kills it, at most 3600; not set means Docker's 10 seconds. See [Stop a container cleanly](/docs/guides/services/#stop-a-container-cleanly) |
| `read_only` | bool | `false` | none | Container only: read-only root filesystem |
| `log_max_mb` | integer, MB | `0` (not set) | none | Container only: log rotation size |
| `mesh` | bool | `true` | none | Container only: `false` keeps the container off the node's [cluster container network](/docs/guides/cluster-network/#container-network) |
| `on_node_failure` | `move`, `alert`, or absent | absent | none | What the [service reconciler](/docs/guides/services/#keep-services-running) does when the node is offline past `services.node_grace_secs` or drained. Absent: `move` for a container with no volumes, devices or env files, `alert` otherwise. An update that leaves it out keeps the stored value. A systemd service is never moved. Set it with `--file` |
| `restart_policy` | `no`, `always`, `unless-stopped`, `on-failure`, or absent | absent | `--restart-policy` | When the service is restarted. When it is absent, `restart` decides: `true` is `unless-stopped`. A native service maps it onto systemd `Restart=` |
| `restart_max_attempts` | integer, 0 to 1000 | `0` (no limit) | `--restart-max-attempts` | `on-failure` only: stop restarting after this many restarts. A clean exit (status 0) is never restarted. A deploy or a manual start begins a new count |
| `cap_add` | list of capability names | `[]` | `--cap-add` | Container only: Linux capabilities to add, such as `NET_ADMIN`. Deploying needs `stack.privileged` |
| `cap_drop` | list of capability names | `[]` | `--cap-drop` | Container only: Linux capabilities to drop; `ALL` drops every one |
| `ulimits` | list of `{name, soft, hard}` | `[]` | none | Container only: resource limits such as `nofile`. `-1` means unlimited, and `soft` may not exceed `hard` |
| `tmpfs` | list of `{target, size_mb}` | `[]` | `--tmpfs` | Container only: tmpfs mounts, at most 20. A `size_mb` of `0` means Docker's default |
| `dns` | list of IP addresses | `[]` | `--dns` | Container only: DNS servers, at most 8 |
| `sysctls` | list of `[key, value]` pairs | `[]` | none | Container only: kernel parameters such as `net.core.somaxconn`. Deploying needs `stack.privileged` |
| `devices` | list of `{host, container, permissions}` | `[]` | none | Container only: host devices under `/dev/`. `permissions` is drawn from `rwm` and defaults to `rwm`. Deploying needs `stack.privileged` |
| `init` | bool | `false` | `--init` | Container only: run Docker's init as PID 1 |
| `networks` | list of Docker network names | `[]` | `--network` | Container only: existing networks on the node to connect to as well, at most 10 |
| `secret_files` | list of `{kind: secret\|config, item, target, mode?, uid?, gid?}` | `[]` | `--secret`, `--config` | Credential vault items mounted as files, by name (D-179). `target` is an absolute path; `mode` defaults to `0400` (secret) or `0444` (config). At most 50. Values never appear here |
| `inject_log_key` | bool | `false` | `--inject-log-key` | Forge makes a managed log ingest key and adds `FORGE_LOG_KEY` and `OTEL_EXPORTER_OTLP_HEADERS` to the environment at deploy. Never sent to a node as a setting |
| `collect_logs` | bool | `false` | `--collect-logs` | Nodes collect the service's console output (container output or systemd journal) and its `log_files`. Never sent to a node in a spec; nodes learn it from the heartbeat. `forge services apply` keeps the stored value |
| `log_files` | list of absolute paths | `[]` | `--log-file` | Log files the node tails into Logs (source `file`). `*` and `?` only in the file name, no `[`, no `..`, at most 16 entries of up to 512 characters. Only files whose resolved path is inside `/srv/forge/apps/<environment>/<service>` or the host side of one of the service's bind mounts are read. A deploy needs an agent that reports the `log_files` fact. `forge services apply` keeps the stored list, because a services file has no field for it. See [Log files](/docs/reference/log-ingest-formats/#log-files) |
| `version` | integer | absent | none | Update only: the `version` you read. If the service was saved since then, the update fails with `409` |

Example `app.json` for a container:

```json
{
  "environment_id": "<environment-id>",
  "name": "web",
  "runtime": "container",
  "image": "nginx:1.27",
  "ports": ["8080:80"],
  "env": [{ "key": "MODE", "value": "prod" }],
  "memory_mb": 256,
  "healthcheck": { "command": "curl -fsS http://localhost/ || exit 1" }
}
```

Example `app.json` for a native service with a runtime:

```json
{
  "environment_id": "<environment-id>",
  "name": "api",
  "runtime": "systemd",
  "command": "python3 -m http.server 8080",
  "listen_port": 8080,
  "dependencies": [{ "package": "python", "version": "system" }]
}
```

Health checks beyond the container `healthcheck` are not part of the
definition; an update keeps them. See
[`forge services health`](#forge-services-health).

## Docker Swarm

For a service in a Swarm-mode cluster (see
[Docker Swarm](/docs/guides/docker-swarm/)). Changes need `deploy` on the
service and start a job; add `--wait` to wait for it.

### forge services swarm status

The Swarm service: settings, tasks, HA report

**Synopsis**

```text
forge services swarm status [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |

**Examples**

```sh
# Replicas and tasks of a Swarm service
forge services swarm status <service> --environment lab
```

### forge services swarm deploy

Apply the current spec to the swarm (skipped when unchanged)

**Synopsis**

```text
forge services swarm deploy [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

**Examples**

```sh
# Deploy the service to the swarm and wait
forge services swarm deploy <service> --environment lab --wait
```

### forge services swarm scale

Set the replica count (0 to 1000)

**Synopsis**

```text
forge services swarm scale [OPTIONS] <SERVICE> <REPLICAS>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `<replicas>` | string | - | yes | Replica count (0 to 1000) | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

**Examples**

```sh
# Run five replicas
forge services swarm scale <service> 5 --wait
# Stop every replica without removing the service
forge services swarm scale <service> 0 --wait
```

### forge services swarm restart

Restart every task, one batch at a time

**Synopsis**

```text
forge services swarm restart [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

**Examples**

```sh
# Restart every task, one update at a time
forge services swarm restart <service> --wait
```

### forge services swarm rollback

Go back to the previous release

**Synopsis**

```text
forge services swarm rollback [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |
| `--yes` | flag | - | no | Skip the confirmation prompt | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

**Examples**

```sh
# Go back to the previous spec
forge services swarm rollback <service> --yes --wait
```

### forge services swarm remove

Remove the Swarm service (the Forge service stays). Before it runs, it shows the service's name and asks you to type it, also when you passed an id; `--yes` cannot
skip this (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge services swarm remove [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

**Examples**

```sh
# Remove the service from the swarm
forge services swarm remove <service> --environment lab --wait
```

### forge services swarm logs

The last lines of the service's logs

**Synopsis**

```text
forge services swarm logs [OPTIONS] <SERVICE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<service>` | string | - | yes | Service id or name | - |
| `--environment` | string | - | no | The service's environment (id or name), when the name is ambiguous | - |
| `--tail` | integer | `200` | no | Lines from the end | - |

**Examples**

```sh
# The last 200 log lines of every task
forge services swarm logs <service> --tail 200
```

