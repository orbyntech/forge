---
title: Durable jobs
description: Leases, fencing tokens, idempotency, step state, retries and crash recovery.
sidebar:
  order: 3
---

Every operation that changes infrastructure runs as a **job**: a database row
plus an ordered list of named steps defined by a job handler. Jobs survive
control-plane restarts without Redis or a message broker.

## Lifecycle

```diagram
alt: Job states
states:
  path:
    - { state: queued, edge: claim }
    - { state: running, edge: all steps ok, tone: accent }
    - { state: succeeded, tone: ok }
  transitions:
    - { from: running, to: queued, when: retry (backoff) }
    - { from: running, to: failed, when: "fatal / retries exhausted / denied", tone: danger }
    - { from: running, to: cancelled, when: cancel, tone: muted }
```

## How durability works

1. **Claim with a lease.** A worker atomically sets `status = running`, a
   `lease_expires_at`, and increments `lease_token` (the *fencing token*).
2. **Run one step.** While it runs, the worker renews the lease every
   `lease / 3`.
3. **Persist.** On success it writes the carried `state` and advances
   `current_step`, but only if its fencing token still matches.
4. **Crash.** If the process dies, the lease expires. The next worker claims
   the job with a new token and resumes at the first incomplete step. Writes
   from the old worker are rejected because its token is stale.

Because a step may run again after a crash, **steps must be idempotent**.

## Cancellation

Cancelling a queued or running job (`job.cancel`) marks it `cancelled`.
Steps already done stay done: Forge does not undo them. The running step is
stopped, and no further step runs. Cancelling a job that has already finished
returns `409`.

## Running a job again

`POST /api/v1/jobs/{id}/retry` (`forge jobs retry <id>`) submits a new job
with the same kind, target and input as a finished job that `failed` or was
`cancelled`. It needs `job.retry` on the old job, and the new job is
authorized like any submission of its kind (`job.create` plus the handler's
action), as the caller, with the caller's MFA state. The old job stays as it
was; the answer is the new job. Retrying a job that is still queued, running
or succeeded returns `409`. The retry is audited as `job.retry` (denials
included), with the old and new job ids.

Only kinds that are safe to run again exactly as they were stored can be
retried: `diagnostics.sleep`, `docker.endpoint.enable` and
`docker.endpoint.disable` (each handler says so with
`JobHandler::retryable`, `false` by default). Other kinds are checked where
they are started: one rollout at a time, the state of an installation, a
deploy spec read at the time, a saved credential of the person who started
it. Replaying them would skip those checks, so their retry returns `409`:
start the change again where it was made. A job that finished more than 7
days ago returns `409` too. Retrying a job someone else started also needs
`workspace.manage` on its workspace.

The runner checks every step as the job's principal, and the policy engine
refuses every action of a disabled or deleted account (and of a service
account whose owner is disabled), so their jobs stop at the next step.
Disabling a person also cancels their queued and running jobs at once.

In the console, the **Jobs** drawer in the header lists running jobs first,
then the rest grouped by time (just now, earlier today, yesterday, older).
Each row shows what the job does and on which node, coloured by kind and
status, and running rows have a cancel action. The status filters show counts.

Read-only checks the console runs on its own, such as ingress status polls
and fact collection, are hidden by default. Select **Show
background checks** to see them; runs of the same check are folded into one
row (`×12`). A failed check always shows, marked **check failed** in amber
rather than as a failed action.

A job's detail shows its status, a timeline of its steps with durations, the
error of a failed step with a hint, a summary of known results (for example
ingress status), its console output, and the raw payload and result.

## Idempotency keys

`POST /api/v1/jobs` and server commands accept `idempotency_key`. Submitting
the same `(kind, idempotency_key)` twice returns the original job.

## Retries

A step returns `Retryable` or `Fatal`. Retryable failures re-queue the job with
exponential backoff and full jitter (base 1 s, max 5 min) until
`max_attempts`; the same step runs again.

## Authorization

Submission checks `job.create` plus the handler's action (for example
`server.manage` for read-only agent commands). The runner re-checks the
handler's action before every step with the authorization context captured at
submission (including MFA). A revoked role makes the next step fail with
`denied`, and the denial is audited.

## Built-in job kinds

| Kind | Steps | Action |
| --- | --- | --- |
| `agent.command` | `dispatch`, `await_result` | `server.manage` (read-only) / `server.command` (mutating) |
| `diagnostics.sleep` | `first`, `second`, `third` | `job.create` |

Reading containers (`info`, `list`, `images`, `inspect`, `logs`, `stats` and
`runtime` of `POST /servers/{id}/containers`) does not create a job. The API
authorizes the call, sends one signed command to the node and returns the
answer. A denied read is written to the audit log; a successful one is not.
Changing a container, and revealing its environment values, are jobs.

`diagnostics.sleep` exists to demonstrate and test crash recovery: kill the
server during step two and it continues after restart.

## Adding a job kind

Implement `forge_jobs::JobHandler` and register it in
`src/forge/crates/apps/forge-server/src/state.rs`. The engine does not change.

```rust
#[async_trait]
impl JobHandler for MyJob {
    fn kind(&self) -> &'static str { "proxy.apply" }
    fn steps(&self) -> &'static [&'static str] { &["validate", "stage", "apply", "verify"] }
    fn required_action(&self, _payload: &Value) -> Action { Action::ServerCommand }
    async fn run_step(&self, index: usize, ctx: &mut StepContext) -> Result<(), StepError> { /* … */ }
}
```
