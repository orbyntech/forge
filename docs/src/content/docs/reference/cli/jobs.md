---
title: forge jobs
description: List, inspect, wait for, follow, cancel and retry Forge's durable jobs from the command line.
sidebar:
  order: 6
---

`forge jobs` reads and controls the durable jobs that run every long or
remote operation, such as a stack deploy or a command on a node. For how jobs
work, read [Durable jobs](/docs/concepts/jobs/). The commands use the
[job endpoints](/docs/reference/rest-api/#jobs). Every command takes the
[global flags](/docs/reference/cli/#global-flags).

`<job>` is a job id. Commands that start jobs, such as
[`forge stacks deploy`](/docs/reference/cli/stacks/#forge-stacks-deploy), print
the ids. A job's `status` is `queued`, `running`, `succeeded`, `failed` or
`cancelled`; the last three are final.

## Permissions

| Commands | Cedar action | Scope | MFA |
| --- | --- | --- | --- |
| `list`, `get`, `steps`, `wait`, `watch` | `view` | the job | no |
| `cancel` | `job.cancel` | the job | no |
| `retry` | `job.retry`, and what starting that kind of job needs | the job, and the job's resource | no |

`job.cancel` and `job.retry` are in the `platform_admin`, `workspace_admin`
and `operator` roles. See the [Cedar schema](/docs/reference/cedar-schema/).

## Commands

| Command | What it does |
| --- | --- |
| [`forge jobs list`](#forge-jobs-list) | Lists recent jobs, newest first |
| [`forge jobs get`](#forge-jobs-get) | Shows one job |
| [`forge jobs steps`](#forge-jobs-steps) | Lists a job's steps with status and error |
| [`forge jobs wait`](#forge-jobs-wait) | Waits until a job finishes, then prints it |
| [`forge jobs watch`](#forge-jobs-watch) | Follows a job's steps and live output until it finishes |
| [`forge jobs cancel`](#forge-jobs-cancel) | Asks a queued or running job to stop |
| [`forge jobs retry`](#forge-jobs-retry) | Runs a failed or cancelled job again as a new job |

### forge jobs list

Lists recent jobs you can see, newest first. Needs `view` on each job; jobs
you cannot see are left out.

**Synopsis**

```text
forge jobs list [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--status <STATUS>` | enum: `queued`, `running`, `succeeded`, `failed`, `cancelled` | all | no | Only jobs with this status | `--status failed` |
| `--workspace <WORKSPACE>` | workspace id | none | no | Only this workspace's jobs | `--workspace <workspace-id>` |
| `--kind <KIND>` | string, exact | none | no | Only jobs of this kind | `--kind agent.command` |
| `--resource <RESOURCE>` | entity reference, `<kind>:<id>` | none | no | Only jobs on this resource | `--resource server:<node-id>` |
| `--principal <PRINCIPAL>` | `user:<id>` | none | no | Only jobs started by this user | `--principal user:<user-id>` |
| `--since <SINCE>` | duration (`90s`, `30m`, `12h`, `7d`), RFC 3339, or epoch milliseconds | none | no | Only jobs created at or after this time. A duration counts back from now | `--since 1d` |
| `--before <MS>` | integer, epoch milliseconds | none | no | Only jobs created before this time: a cursor, the `created_at` of the last row you have | `--before 1794590525506` |
| `--limit <N>` | integer | `50` | no | Rows per page. `0` prints every row | `--limit 100` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print. The footer under the table says which page comes next | `--page 2` |
| `--all` | flag | off | no | Every row on one page (same as `--limit 0`). Cannot be combined with `--page` | `--all` |

The server returns at most 500 jobs per request; the CLI follows the
`created_at` cursor until the page is covered. The server fills each of its
pages with jobs you can see, reading further when it leaves some out. With
`--all` the CLI asks for at most 10,000 jobs.

**Examples**

```sh
# The 50 most recent jobs
forge jobs list
# The last 10 failed jobs
forge jobs list --status failed --limit 10
# Failed rollouts of the last day on one service
forge jobs list --status failed --kind deploy.rollout --resource service:<service-id> --since 1d
# Jobs one user started this week
forge jobs list --principal user:<user-id> --since 7d
# Ids and errors of failed jobs, for a script
forge -o json jobs list --status failed | jq -r '.result[] | "\(.id) \(.last_error)"'
```

**Output**

```text
ID                                    KIND           STATUS     STEP  ERROR
01900000-0000-7000-8000-000000000008  agent.command  succeeded  2     -
01900000-0000-7000-8000-000000000007  agent.command  succeeded  2     -
01900000-0000-7000-8000-000000000009  stack.action   succeeded  3     -
01900000-0000-7000-8000-000000000010  stack.action   succeeded  3     -
01900000-0000-7000-8000-000000000011  stack.action   succeeded  3     -
```

`STEP` is the index of the next step to run. With `-o json`, `result` is an
array of job objects; see [`forge jobs get`](#forge-jobs-get) for the
fields.

```json
{
  "result": [
    {
      "attempts": 0,
      "context": {
        "mfa": true
      },
      "created_at": 1794590525506,
      "current_step": 2,
      "id": "01900000-0000-7000-8000-000000000008",
      "kind": "agent.command",
      "last_error": null,
      "status": "succeeded",
      …
    },
    …
  ],
  "schema": "forge.cli/v1"
}
```

Exit codes: `0` success; `2` an unknown `--status`, a bad `--since`, or a
`--resource` or `--principal` the server cannot read; `3` not signed in.

**See also**: [`forge jobs get`](#forge-jobs-get),
[Durable jobs](/docs/concepts/jobs/).

### forge jobs get

Shows one job: its kind, payload, status, step and state. `forge jobs show`
is an alias. Needs `view` on the job.

**Synopsis**

```text
forge jobs get [OPTIONS] <JOB>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<job>` | job id | — | yes | The job | `01900000-0000-7000-8000-000000000008` |

**Examples**

```sh
# One job
forge jobs get <job-id>
# Only its status
forge -o json jobs get <job-id> | jq -r .result.status
```

**Output**

The table output prints the job as a key/value list. With `-o json`:

```json
{
  "result": {
    "attempts": 0,
    "context": {
      "mfa": true
    },
    "created_at": 1794590525506,
    "current_step": 2,
    "id": "01900000-0000-7000-8000-000000000008",
    "idempotency_key": null,
    "kind": "agent.command",
    "last_error": null,
    "lease_expires_at": null,
    "lease_owner": null,
    "lease_token": 1,
    "max_attempts": 3,
    "next_run_at": 1794590525506,
    "payload": {
      "command": {
        "type": "ping"
      },
      "server_id": "01900000-0000-7000-8000-000000000004"
    },
    "principal": {
      "id": "01900000-0000-7000-8000-000000000003",
      "type": "user"
    },
    "resource": {
      "id": "01900000-0000-7000-8000-000000000004",
      "kind": "server"
    },
    "state": {
      "operation_id": "685948c010b09b32c62c17bc3e06bab2",
      "output": {
        "pong": true,
        "uptime_secs": 650
      }
    },
    "status": "succeeded",
    "updated_at": 1794590525553,
    "workspace_id": "01900000-0000-7000-8000-000000000001"
  },
  "schema": "forge.cli/v1"
}
```

| Field | Description |
| --- | --- |
| `kind` | Job kind, such as `agent.command`, `stack.action`, `app.action` or `package.action` |
| `payload` | What the job was asked to do |
| `state` | Data carried between steps, saved after each step. `output` holds the node's result |
| `status` | `queued`, `running`, `succeeded`, `failed` or `cancelled` |
| `current_step` | Index of the next step to run |
| `attempts`, `max_attempts` | Tries so far and the most tries allowed |
| `context.mfa` | Whether the session that started the job was MFA-verified |
| `principal` | Who started the job |
| `resource` | What the job acts on |
| `last_error` | The last error, or `null` |
| `lease_owner`, `lease_expires_at`, `lease_token` | Which server process holds the job, until when, and its fencing token |
| `created_at`, `updated_at`, `next_run_at` | Epoch milliseconds |

Exit codes: `0` success; `3` not signed in; `4` no `view` on the job; `6` no
such job.

**See also**: [`forge jobs steps`](#forge-jobs-steps),
[`forge jobs watch`](#forge-jobs-watch).

### forge jobs steps

Lists a job's steps with their status and error. Needs `view` on the job.

**Synopsis**

```text
forge jobs steps [OPTIONS] <JOB>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<job>` | job id | — | yes | The job | `01900000-0000-7000-8000-000000000008` |

**Examples**

```sh
# Where did a job stop?
forge jobs steps <job-id>
```

**Output**

```text
#  STEP          STATUS     ERROR
0  dispatch      succeeded  -
1  await_result  succeeded  -
```

```json
{
  "result": [
    {
      "error": null,
      "finished_at": 1794590525536,
      "index": 0,
      "job_id": "01900000-0000-7000-8000-000000000008",
      "name": "dispatch",
      "started_at": 1794590525515,
      "status": "succeeded"
    },
    {
      "error": null,
      "finished_at": 1794590525552,
      "index": 1,
      "job_id": "01900000-0000-7000-8000-000000000008",
      "name": "await_result",
      "started_at": 1794590525539,
      "status": "succeeded"
    }
  ],
  "schema": "forge.cli/v1"
}
```

`started_at` and `finished_at` are epoch milliseconds; `finished_at` is
`null` while the step runs.

Exit codes: `0` success; `3` not signed in; `4` no `view` on the job; `6` no
such job.

**See also**: [`forge jobs get`](#forge-jobs-get).

### forge jobs wait

Waits until a job finishes, then prints it. The CLI polls the job, starting
every half second and backing off to every 5 seconds. Needs `view` on the
job.

**Synopsis**

```text
forge jobs wait [OPTIONS] <JOB>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<job>` | job id | — | yes | The job | `01900000-0000-7000-8000-000000000008` |
| `--timeout-secs <TIMEOUT_SECS>` | integer, seconds | `1800` | no | How long to wait before exit `8`. The job keeps running | `--timeout-secs 300` |

**Examples**

```sh
# Wait for a job, then print it
forge jobs wait <job-id>
# In a script: stop the pipeline when the job fails
forge jobs wait <job-id> --timeout-secs 600 || exit 1
```

**Output**

When the job succeeds, the job as in [`forge jobs get`](#forge-jobs-get):
a key/value list, or `{ "schema": "forge.cli/v1", "result": { … } }` with
`-o json`. When it fails, is cancelled or the wait times out, it prints the
error instead, with the code `job_failed`, `job_cancelled` or `timeout`.
Shape from the server's schema; not captured on a live system.

Exit codes: `0` the job succeeded; `3` not signed in; `4` no `view` on the
job; `6` no such job; `8` the wait timed out (the job keeps running); `10`
the job failed or was cancelled.

**See also**: [`forge jobs watch`](#forge-jobs-watch).

### forge jobs watch

Follows a job until it finishes. Each step change and the node's live
output go to stderr; the final job goes to stdout. With `-o json`, stderr
stays quiet. Needs `view` on the job.

**Synopsis**

```text
forge jobs watch [OPTIONS] <JOB>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<job>` | job id | — | yes | The job | `01900000-0000-7000-8000-000000000008` |
| `--timeout-secs <TIMEOUT_SECS>` | integer, seconds | `1800` | no | How long to follow before exit `8`. The job keeps running | `--timeout-secs 300` |

**Examples**

```sh
# Follow a job in the terminal
forge jobs watch <job-id>
# Follow a job and keep the result for a script
forge jobs watch <job-id> -o json > job.json
```

**Output**

On stderr, one line per finished step, followed by the node's output as it
arrives:

```text
  step 0 dispatch: succeeded
  step 1 await_result: succeeded
```

On stdout, the final job as in [`forge jobs get`](#forge-jobs-get). When
the job failed or was cancelled, the table output prints the job and then
the error on stderr. With `-o json`, stdout holds exactly one document: the
job when it succeeded, or only the [error document](/docs/reference/cli/#exit-codes)
(code `job_failed` or `job_cancelled`) when it did not. Shape from the CLI's
source; not captured on a live system.

Exit codes: `0` the job succeeded; `3` not signed in; `4` no `view` on the
job; `6` no such job; `8` the timeout ran out (the job keeps running); `10`
the job failed or was cancelled.

**See also**: [`forge jobs wait`](#forge-jobs-wait),
[`forge jobs cancel`](#forge-jobs-cancel).

### forge jobs cancel

Asks a queued or running job to stop. The running step stops at once, and
Forge tells the node to stop an operation it still runs for the job. It asks
first unless you pass `--yes`. Needs `job.cancel` on the job.

**Synopsis**

```text
forge jobs cancel [OPTIONS] <JOB>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<job>` | job id | — | yes | The job | `01900000-0000-7000-8000-000000000008` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

:::caution
A cancelled job can leave its work half done, for example a package that is
partly installed. Check the node before you start the job again.
:::

**Examples**

```sh
# Cancel a job, then confirm its status
forge jobs cancel <job-id> --yes
forge jobs get <job-id>
```

**Output**

Nothing on success. With `-o json`, `result` is `null`. Shape from the
server's schema; not captured on a live system.

Exit codes: `0` the job is cancelled; `1` you did not answer `yes`; `2` a
change without `--yes` where no prompt is possible; `3` not signed in; `4`
no `job.cancel`; `6` no such job; `7` the job already finished.

**See also**: [`forge jobs get`](#forge-jobs-get),
[Durable jobs](/docs/concepts/jobs/).

### forge jobs retry

Runs a failed or cancelled job again. Forge queues a new job with the same
kind, resource, payload and attempt budget, started by you; the old job stays
as it was. Prints the new job. Needs `job.retry` on the job, and whatever
starting that kind of job needs. A job someone else started also needs
`workspace.manage` on its workspace. Only kinds that are safe to run again
as stored can be retried (`diagnostics.sleep`, `docker.endpoint.enable`,
`docker.endpoint.disable`), and only within 7 days of finishing; for any
other kind, start the change again where it was made (a deploy, a rollout,
an install), so its checks run now.

**Synopsis**

```text
forge jobs retry [OPTIONS] <JOB>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<job>` | job id | — | yes | The failed or cancelled job | `01900000-0000-7000-8000-000000000008` |

:::caution
The new job runs the same payload as the old one. If the old job did part of
its work before it failed, check what it left behind before you retry it.
:::

**Examples**

```sh
# Retry a failed job and follow the new one
NEW=$(forge -o json jobs retry <job-id> | jq -r .result.id)
forge jobs watch "$NEW"
```

**Output**

```text
ID                                    KIND           STATUS  STEP  ERROR
01900000-0000-7000-8000-000000000021  agent.command  queued  0     -
```

With `-o json`, `result` is the new job, as in
[`forge jobs get`](#forge-jobs-get). Shape from the server's schema; not
captured on a live system.

Exit codes: `0` the new job is queued; `3` not signed in; `4` no `job.retry`
on the job, no right to start that kind of job, or someone else's job without
`workspace.manage`; `6` no such job; `7` the job is not failed or cancelled,
finished more than 7 days ago, or is of a kind that cannot be retried.

**See also**: [`forge jobs watch`](#forge-jobs-watch),
[Durable jobs](/docs/concepts/jobs/#running-a-job-again).
