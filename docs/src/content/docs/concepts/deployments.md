---
title: Deployments and releases
description: How Forge turns a forge.deploy.yaml into an immutable release and rolls it out to a service's nodes with slots, traffic weights, health gates and rollback.
sidebar:
  order: 16
---

This page explains how Forge rolls a new version of a service out to its
nodes: what a release is, how two copies run side by side, how traffic moves
between them, and what happens when something fails. For the steps, see
[Deploy a service from YAML](/docs/guides/deploy-with-yaml/); for every field,
see [Deployment YAML](/docs/reference/deployment-yaml/).

## Releases and deployments

A **release** is an immutable, numbered snapshot of one service: its runtime
fields, its environment variables (secret values sealed as they were when
the release was made), its artifact and its rollout policy. Releases are
numbered per service from 1. The YAML text the release was made from is kept
with it, with its SHA-256.

A **deployment** is one rollout of one release. It has a kind (`apply`,
`rollback` or `auto_rollback`), a plan, a state and an event log. Applying a
document creates a release and a deployment; redeploying or rolling back
creates a deployment of an existing release.

```diagram
alt: Deployment pipeline and states
caption: "`forge.deploy.yaml` → release #7 (snapshot) → deployment → plan → steps on nodes"
states:
  path:
    - { state: pending, edge: "" }
    - { state: running, dir: both, tone: accent }
    - { state: paused }
  transitions:
    - { from: running, to: awaiting_approval, when: "⇅ approval gate" }
    - { from: running, to: succeeded, tone: ok }
    - { from: running, to: failed, tone: danger }
    - { from: running, to: aborted, tone: muted }
    - { from: running, to: rolled_back, tone: warn }
```

When a deployment succeeds, the service becomes the release: its stored
spec and environment are replaced by the release's. The release that served
before is recorded on the deployment as `from_release`.

A YAML deployment wraps a service: it does not introduce a new kind of
object. The service still appears on its environment's page, and **Deploy** on
the service page deploys the service's current definition: with its release
strategy, or in place.

### Which deploys use the strategy

A deployment document always rolls out with the strategy it names. **Deploy**,
a deploy webhook and a watched tag depend on the service's **Use the release
strategy** setting:

| Setting | An ordinary deploy |
| --- | --- |
| Off | Replaces the running copy in place, with a short interruption |
| On | Creates a release and rolls it out with the strategy you picked, or the last release's, or `rolling`, `start-first` when there is none |
| Automatic | As **On** once an endpoint routes to the service, as **Off** before that |

Picking another strategy than the last release's keeps that release's timings,
batch size and approvals. New copies start first, and a canary moves 10 %, then
50 %, then all of the traffic, a minute apart. For other steps, deploy a
document with them.

New services start as automatic. Services that existed before this setting are
off, and stay off until you turn it on. Automatic also stays off for a service
that mounts writable volumes, because two copies would write to the same files,
and for an adopted service until its first deploy. Turn the setting on yourself
if two copies can share the data.

A deploy that should use the strategy but cannot, for example because no
endpoint routes to the service, is refused with the reason. Forge never
replaces the copy in place instead. Docker Swarm services have their own
update settings and do not use this one.

An in-place deploy is done when the new copy has run for five seconds without a
restart. If its program keeps ending for half a minute, or ends with an error and
is not started again, the deploy fails and says so. A program that ends with exit
code 0 and is not started again has done its work. The old copy is gone by then:
an in-place deploy never rolls back by itself. Fix the service and deploy again,
or go back to a release. This needs agent 0.1.10 or later on the node.

An in-place deploy of a service that has releases updates the record of the
copy that serves. If the definition is no longer the one of a release, the
copy is listed with release `0`, and **Roll back** goes to the last release.

### Every deploy in one feed

A release rollout is not the only way a service changes. **Deploy** on a
service page (or `forge services deploy`), a deploy on one node, a services
file apply or scale (`forge services apply` and `scale`), an environment
promote or redeploy, a deploy webhook, a stack deploy or stack document apply
(`forge stacks apply`) and a tag watch's redeploy only start jobs on the
nodes. Forge records each of them as a **deploy run**: what was deployed,
what started it (`manual`, `webhook`, `stack` or `tag_watch`), as whom, and
the jobs it started. A services file apply records one run per service it
deploys; a scale down, which deploys nothing, records none. A release
rollout's `source` is `release`. On a Docker Swarm cluster, a stack deploy
(`POST /stacks/{id}/deploy` or `/swarm/deploy`) is a `stack` run, and a
service's deploy or rollback from its **Swarm** tab (`POST
/services/{id}/swarm`) is a `manual` run; scale, restart and remove deploy
nothing and record none. App Store installs are not in the feed.

The deployments feed and its counts (the **Deploys today** figure on
**Overview**, the **Recent deployments** card, a project's and an
environment's deploy history, `forge deployments`) read rollouts and runs
together. A run stores no state of its own: its status is read from its jobs
each time the feed is read. It is `running` while a job is queued or
running, then `failed`, `aborted` (a job was cancelled) or `succeeded`. Nothing
has to follow the jobs, and the status cannot fall behind them.

The **Recent deployments** card shows the last seven days in figures (deploys,
failures and rollbacks), then the deployments, newest first. Each row has the
project and environment, the status, what started it and how long it took.
**Load more** shows older ones.

Select a deploy in the feed to watch it: a rollout opens its steps and
events; any other deploy shows its trigger, its target, who it ran as, and
each job's steps and output live, one tab per node.

## Slots

To start a new release without stopping the old one, a node runs two copies
of the service side by side, in **slots** `a` and `b`:

| Copy | Container or systemd unit | Host ports |
| --- | --- | --- |
| Unslotted instance | `forge-app-<env>-<service>` | The service's own ports |
| Slot `a` | `forge-app-<env>-<service>--a` | Its own ports from 20000–29999 |
| Slot `b` | `forge-app-<env>-<service>--b` | Its own ports from 20000–29999 |

Each slot gets one host port per published container port (or one for a
native service's `listenPort`) from the pool 20000–29999. A slot keeps its
ports across releases, and no two services share one. A native service in a
slot gets its port in `$PORT` and must listen on it.

A new release goes into the slot that does not serve now (`a` if nothing
serves yet). A service deployed before slots existed runs as the unslotted
instance; its first slotted rollout starts slot `a` next to it and stops it
once traffic has moved. Until then the unslotted instance is listed with
100% of the traffic, so an endpoint applied during the rollout keeps it.

Strategies that never run two copies at once (`recreate`, and `rolling` or
`manual` with `replacement: stop-first`) deploy in place: into the slot that
serves now, or into the unslotted instance.

### The container name changes once

A copy in a slot has another container name than the unslotted instance:
`forge-app-<env>-<service>--a` instead of `forge-app-<env>-<service>`. After
the first side-by-side release the old name no longer exists, so other
services that connect to it stop working.

Let other services use an endpoint instead: its name stays the same through
every release. An endpoint can be reachable
[only inside your network](/docs/guides/ingress/#serve-an-endpoint-only-inside-your-network).

Before that first release, Forge looks for the old name in the plain
variables, commands and entrypoints of the workspace's other services. When
one uses it, the release is refused with `409` and the code
`container_name_in_use`, also from a webhook or a pipeline. Change those
services first, or confirm with `--allow-name-change`. Secret variables,
mounted files and compose stacks are not searched.

### Both versions use the same data

During a side-by-side release the old and the new version run at the same
time and share the database, queues and volumes:

- A schema change must work with both versions. Add columns and tables first,
  release the code that uses them, and remove the old ones in a later release.
- A rollback starts the earlier version again. It does not undo database
  migrations, so the earlier version must work with the new schema.
- Two copies with the same writable volume write to the same files. The plan
  says so when it applies. Use `recreate` for programs that expect to be alone.
- Schedulers and queue consumers run twice for the length of the switch.

While a rollout runs, nothing else replaces its copies: **Deploy**, a webhook
and **Remove** answer `409` for that service, and a watched tag waits until it
is over. Abort the rollout first if you need to act at once.

A node that a new release leaves out stops getting traffic first. After
`drainTimeout` the service is removed there.

:::note
Slot ports are reached only through a Forge endpoint. Edge nodes must be
able to reach the service's nodes on 20000–29999. Clients that connect to
a node's own port directly do not follow a slotted rollout, which is why
the planner refuses slotted strategies for a service no endpoint routes to.
:::

## Plans and safety refusals

Before anything starts, the planner turns the policy and the current state
of each node into an ordered list of steps:

| Step | Does |
| --- | --- |
| `start` | Deploys the release into the listed copies (in parallel) |
| `gate` | Waits until the copies are ready, then stable |
| `route` | Sets traffic weights and re-applies the service's endpoints |
| `wait` | Holds for draining or a canary pause, with optional traffic gates |
| `approve` | Waits for an approval |
| `stop` | Stops and removes old copies |

`forge deploy plan` and the console's **Plan** button show this list
without starting anything. The planner refuses, rather than risk an outage,
when:

- a node of the placement is offline;
- the strategy runs two copies side by side but no endpoint routes to the
  service (the new copy's ports would be unreachable);
- a `job` would run in slots (a job takes no traffic);
- stop-first would take every running copy down at once and
  `allowDowntime` is not set.

`recreate` is allowed but the plan says `downtime: yes`.

## Strategies

| Strategy | Copies at once | Traffic moves | Use it for |
| --- | --- | --- | --- |
| `rolling`, `start-first` (default) | Old and new on the nodes of one batch | Batch by batch, 0 → 100 % per node | Most services behind an endpoint |
| `rolling`, `stop-first` | One per node | Node leaves traffic, is replaced, comes back | Services that cannot run twice on a node, or have no endpoint; needs two or more nodes or `allowDowntime` |
| `recreate` | One per node | All nodes replaced at once | Jobs, singletons, schema changes that cannot run mixed; causes downtime |
| `blue-green` | Old and new on every node | All at once, after every node is ready | Fast, clean switch with an instant way back until the old copies stop |
| `canary` | Old and new on every node | In weighted steps (`10`, `50`, `100` %), with pauses, approvals and traffic gates | Risky changes you want to measure on a share of traffic |
| `manual` | As rolling | Batch by batch, each batch after an approval | Changes someone watches |

Batches are `maxSurge` nodes (start-first) or `maxUnavailable` nodes
(stop-first), or `batchSize` when set. `approval.required` adds one approval
before traffic first moves to the new release.

## Traffic switching

Traffic moves through Forge **endpoints** (sites served by Nginx on edge
nodes). Each copy has a weight from 0 to 100. A `route` step writes the
weights, then re-applies every endpoint that routes to the service:

- copies with weight 0 are left out of the upstream list (drained);
- other copies are listed with their slot ports. When one copy has a weight
  other than 100, every active server in the list gets an Nginx `weight`;
- path rules that send traffic to the service get the same weights as the
  default rule;
- each edge tests the configuration before it reloads.

The re-apply runs as whoever applied that endpoint last, as certificate
renewals do, so a deployer needs no rights on the endpoint itself. An
endpoint that was never applied is left alone.

Before a new copy gets its first traffic, every edge of those endpoints opens
a TCP connection to it, at the address and port the endpoint will use. It tries
three times. If an edge cannot connect, the rollout fails, the old copy keeps
serving and the new one is removed. The rollout only warns, and goes on, when
the edge is the node the copy runs on, when the edge does not answer, or when
its agent is too old for the check.

Before a canary starts, Forge also checks that each edge with a path rule to
the service has an agent that can split a rule's traffic. If one cannot, the
rollout fails before any copy starts. Strategies that move all the traffic at
once work with every agent.

On Docker Swarm, Forge does neither check. While active targets serve a rule,
its standby targets have no weights: if they take over during a canary, their
copies share the traffic equally.

After traffic leaves a copy, the plan waits `drainTimeout` so requests in
flight finish, then stops the copy.

For canary gates, the edges' traffic log records the upstream status and
response time of each request (`us=$upstream_status
rt=$upstream_response_time`). Forge counts 5xx answers and failed
connections as errors and computes the 95th percentile per upstream over
the last minute.

## Health gates

A `gate` step asks each new copy's node to probe it now, without waiting
for the regular health cycle. The probe runs the default check (unit active
or container running, plus a TCP connect to the listen port) and each
required HTTP and TCP readiness check of the workload, moved to the slot's
ports. A copy passes when it is ready and then stays ready for
`stabilizationPeriod`. A program that ends and is started again is not ready
in between, and each restart begins the period again. If the copy is not ready
and stable within `startupTimeout`, the step fails.

Forge asks every second. For a container with a Docker health check, the node
has Docker run the first checks 2 seconds apart instead of waiting for the
check's own interval (30 seconds by default). Set another **Start interval**
under **Settings → Health checks**. This needs Docker Engine 25 or
later; older engines wait for the interval. Failures in the first minute do
not count against the container, because it may still be starting.

## Image downloads

A deploy asks the registry what the image's tag points to now, and downloads
only the layers the node does not have. When the image is named by digest and
the node has it, the node does not contact the registry.

The node's regular health runner follows the copy that serves: when traffic
moves to another slot, Forge sends the node the service's policy for that
slot. The policy's revision stays the service's own, so the node never
reports a revision Forge does not know.

Agents too old to answer a probe fail the gate with a message to update the
agent.

## Durability, locking and crash resume

The rollout runs as one durable job, `deploy.rollout`. The plan is stored on
the deployment, and `step` counts the steps done. Each finished step is
saved before the next starts. After a server restart or a lost job lease,
the job continues with the step it was on. Every step is safe to repeat: a
start deploys the copy again, a gate probes again, a route writes the same
weights, a stop of a copy already gone does nothing.

Only one deployment per service runs at a time. A second apply, redeploy or
rollback answers `409 Conflict` until the first ends.

Pause, resume and abort are requests the job reads between steps and while
it waits. A pause during a wait takes effect after the wait. Abort stops a
wait at once.

## Failure and automatic rollback

When a step fails, or someone aborts or rejects the deployment:

1. New copies that never took traffic are stopped and removed. When the old
   copy still serves, the service stays `deployed` and Forge keeps it running;
   the deployment carries the error. That is also so when a container is
   replaced in place and the node refuses the new one before it stops the old
   one, for example because the image cannot be downloaded.
2. The deployment ends `failed` or `aborted`.
3. Forge starts an automatic rollback to `from_release` when all of these
   hold: the deployment failed (not aborted or rejected),
   `rollback.automatic` is true, it was an `apply` (not itself a rollback),
   another release served before, and at least one copy of the new release took
   traffic or replaced the old copy in place, as `recreate` does. The failed
   deployment then ends `rolled_back`, and a new `auto_rollback` deployment
   appears in the history.

Deploys without a document (**Deploy**, a webhook, a watched tag) that follow
the release strategy roll back in the same way. If the service's last document
sets `rollback.automatic: false`, they do not. When a copy is gone and Forge
does not roll back, the deployment's events say why.

A rollback also restores the service's saved definition. Without one, the
definition stays as you saved it, so the next **Deploy** tries the release that
failed again. Change the definition first, or roll back. A new tag from a
webhook is saved only once its release is live.

A rollback is an ordinary deployment of the older release, with that
release's own rollout policy, on the service's current nodes.

:::caution
A rollback restores the service's definition, artifact and environment as
the older release recorded them, including the sealed secret values of that
time. It does **not** undo database migrations, data written by the newer
release, files outside the release folder, or endpoint and DNS changes.
Make schema changes backward compatible, or use `recreate` with a manual
plan for the way back.
:::

## Approvals

Approval steps wait for a person with `deploy.approve` on the service
(roles `platform_admin`, `workspace_admin` and `operator`; not
`developer`). The person who started the deployment cannot approve or
reject it, so every approval involves two people. A deployment nobody
approves within `approval.timeout` fails.

## Permissions

| What | Cedar action | Scope |
| --- | --- | --- |
| Validate a document | signed in | — |
| Plan, apply, redeploy, roll back, pause, resume, abort | `deploy` | The service; for a new service, its environment |
| Add or remove nodes through `placement` | `server.manage` | Each node added or removed |
| Container volumes outside the app folder | `stack.privileged` (MFA) | The environment |
| Approve or reject | `deploy.approve` | The service; never on your own deployment |
| Read releases, deployments, slots | `view` | The service |

## Limitations

- Linux nodes only. Systemd services (`systemd`) need systemd;
  containers need Docker Engine.
- Traffic switching and canary analysis need a Forge endpoint on Nginx edge
  nodes. Without one, use `recreate` or stop-first.
- Canary analysis sees only traffic that passes through Forge endpoints.

## Related

- [Deployment YAML](/docs/reference/deployment-yaml/)
- [Deploy a service from YAML](/docs/guides/deploy-with-yaml/)
- [Deploy from CI](/docs/guides/deploy-from-ci/)
- [Health checks](/docs/concepts/health-checks/)
- [Jobs](/docs/concepts/jobs/)
