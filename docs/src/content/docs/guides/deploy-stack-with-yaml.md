---
title: Deploy a stack from YAML
description: Describe a compose stack's placement and rollout in forge.stack.yaml next to its compose file, then check, plan and roll it out node by node with forge stacks.
sidebar:
  order: 7
---

This guide shows you how to keep a compose stack's placement and rollout in a
`forge.stack.yaml` next to its compose file, so the whole stack lives in your
repository, and how to deploy it with `forge stacks apply`. For every field,
see [Stack YAML](/docs/reference/stack-yaml/). To create a stack by hand in
the console instead, see [Deploy a compose stack](/docs/guides/compose-stacks/).

## Before you begin

- **Permissions.** `stack.manage` on the environment and `server.manage` on
  each node the stack runs on. **Operator**, **Admin** and **Platform admin**
  have both; **Developer** has only `stack.manage`. Stacks with host-access
  settings also need `stack.privileged` (**Admin**, **Platform admin**), with
  an MFA-verified session when MFA is required.
- **Linux nodes with Docker Engine**, enrolled and online. Compose stacks run
  on Linux nodes only.
- **An environment that is not on a Docker Swarm cluster.** Swarm stacks use
  [`forge swarm stacks`](/docs/guides/docker-swarm/).
- **The CLI**, signed in (`forge auth login`). The console has no editor for
  `forge.stack.yaml`; this is a CLI workflow.
- Optional: a [cluster network](/docs/guides/cluster-network/), so services
  reach each other by name across nodes.

## Steps

### 1. Write the stack document

Put `forge.stack.yaml` next to your `compose.yaml`:

```yaml
apiVersion: forge/v1
kind: Stack
metadata:
  name: orders
  environment: prod
spec:
  compose:
    file: compose.yaml
    envFile: prod.env
  placement:
    cluster: c1
  rollout:
    order: node-by-node
    healthTimeout: 5m
```

What each part does, and why:

- `metadata.environment` is the environment's slug: its name in lower case,
  with `-` for other characters. `--environment` on the command line replaces
  it, so one file can serve several environments.
- `spec.compose.file` and `envFile` are paths relative to this document. The
  CLI reads them and sends their text; the server never reads files from your
  machine. Keep `prod.env` out of version control, or write it in CI from your
  secret store.
- `spec.placement` names the nodes (`nodes: [lab-b, lab-c]`) or a cluster
  (`cluster: c1`). With a cluster, every service without its own placement
  runs on each node of the cluster.
- `spec.rollout.order` is `node-by-node` (the default: one node at a time, and
  a failed node stops the rollout) or `all-at-once`. `healthTimeout` (10 s to
  1 h, default `5m`) is how long Forge waits for a node's services to become
  healthy.

To give an environment different placement or rollout, add an entry under
`spec.overrides`; see [Overrides](/docs/reference/stack-yaml/#overrides).

### 2. Check it offline

```sh
forge stacks validate -f forge.stack.yaml
```

`validate` reads the document and the files it names and checks them without
contacting the server, so you can run it in a pre-commit hook. On success it
prints the parsed values:

```text
env_file          yes
environment       prod
health_timeout_s  300
mesh              yes
order             node-by-node
placement:
  cluster  c1
stack             orders
valid             yes
```

An error names the field, for example
`spec.placement: set either nodes or cluster`, and exits `1`.

### 3. See what an apply would do

```sh
forge stacks plan -f forge.stack.yaml
```

The plan asks the server, but changes nothing. It lists the nodes in rollout
order with the services on each, whether each node is on the cluster network,
and every finding of the compose policy:

```text
Stack        orders in prod (update, revision 4)
Rollout      node-by-node, health timeout 5m
Nodes
  lab-b                api, worker
  lab-c                api, worker
Network      cluster network on lab-b, lab-c
info         api: port 8080 binds to 10.64.10.2; list it in `x-forge.public` to publish it on all addresses
```

Read the findings. Each line starts with its severity: `info` is for your
information, `privileged` needs `stack.privileged`, and `blocked` stops the
apply (exit `1`).

### 4. Apply it and follow the rollout

```sh
forge stacks apply -f forge.stack.yaml --wait
```

The command prints the plan again and asks `Apply stack orders to prod?`;
type `yes`, or pass `--yes`. Forge saves a new revision when the compose text
or the `.env` variables changed, and runs one `stack.rollout` job that
deploys the nodes one at a time. Nodes already at that revision are skipped.

With `--wait`, the CLI prints one line per node on standard error as the
rollout goes, then the stack's names when it is live:

```text
· node 01900000-0000-7000-8000-000000000022 deployed
· node 01900000-0000-7000-8000-000000000023 deployed
stack orders revision 4 is live on 2 nodes
names:
  api.orders.prod.c1.local      10.64.10.2, 10.64.12.4
  worker.orders.prod.c1.local   10.64.10.3, 10.64.12.5
```

`--timeout` (minutes, default `60`) limits the wait; the rollout goes on in
Forge after it. Without `--wait`, the command prints the `JOB`, `STACK` and
`REVISION` and returns; follow the job with `forge jobs watch <job-id>`.

:::note
An apply runs as one `stack.rollout` job. Follow it in **Observe → Jobs**
or with `forge jobs`. Unlike a **Deploy** from the stack page or
`forge stacks deploy`, it is not recorded in the deployments feed, so it
does not show on **Overview → Recent deployments**.
:::

### 5. Check the result in the console

1. Open the stack list at `/stacks` and select `orders`.
2. The header shows the deployed revision; the **Services** tab shows each
   node's services with their state and health.
3. The **Revisions** tab lists the new revision with the note
   `apply <hash>`.

<!-- screenshot: the stack page after an apply, Services tab with two nodes and every service running -->

### 6. Roll back

Apply the previous version of the files from your repository, or deploy an
older revision directly:

```sh
forge stacks revisions orders --environment prod
forge stacks rollback orders --environment prod --wait --yes
```

`forge stacks rollback` deploys the revision before the deployed one (or
`--to <revision>`) on every node at once. It is a stack deploy, so it appears
in the deployments feed with the source **Stack**.

## Verify

- The command ends with `stack orders revision <n> is live on <k> nodes` and
  exits `0`.
- `forge stacks show orders --environment prod` shows every node `deployed`
  at that revision.
- `forge stacks revisions orders --environment prod` shows the revision with
  the note `apply <hash>` (the first 12 hex characters of the document's
  SHA-256).
- `forge jobs list` shows the `stack.rollout` job as `succeeded`.

## Troubleshooting

### Common mistakes

- **Paths relative to the wrong folder.** `file` and `envFile` are relative
  to the document, not to your shell. With `-f -` (stdin) they are relative
  to the current folder.
- **Several nodes and no per-service placement.** With `placement.nodes`
  listing more than one node, name each service's node with `x-forge.node`,
  or use `placement.cluster`.
- **Expecting a pipeline to answer the prompt.** In CI, pass `--yes` or the
  global `--non-interactive`, which skips the question for `apply`.
- **Looking for the apply in the deployments feed.** It is a job, not a feed
  entry; see the note in step 4.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| Exit `1`, `placement.nodes lists several nodes; …` | Several nodes and no service names its node | Add `x-forge.node` to the services, or use `placement.cluster` |
| Exit `1`, `metadata.environment: no environment …` | The slug does not match an environment | Use the environment's name in lower case, with `-` for spaces |
| Exit `1`, `spec.compose.file: <path>: …` | The compose file was not found next to the document | Fix the path; it is relative to the document |
| Exit `1`, `the plan has blocked findings` | A setting the policy never allows, such as `build:` | Remove it; build images in CI and reference them by tag |
| Exit `2`, `the rollout ended failed: stopped at node 1 of 3: …` | A node's deploy failed; later nodes kept the old revision | Read the node's error with `forge stacks show`, fix it and apply again; nodes already live are skipped |
| Exit `7` | A rollout of this stack is already running | Wait for it (`forge jobs get <id>`), then apply again |
| Exit `8`, `the rollout is still running; …` | `--timeout` passed | The rollout goes on; follow it with `forge jobs get <id>` |
| Finding `services are reachable from other nodes only through published ports; …` | The cluster has no cluster network | [Create the cluster network](/docs/guides/cluster-network/) |
| Finding `<node>: cluster network not applied yet; …` | The node's network is not in sync | Wait for it, or select **Re-sync now** on the cluster's network tab |

## Next steps

- [Deploy from CI](/docs/guides/deploy-from-ci/#deploy-a-compose-stack)
- [Stack YAML reference](/docs/reference/stack-yaml/)
- [Compose extensions and policy](/docs/reference/compose-extensions/)
- [`forge stacks` reference](/docs/reference/cli/stacks/)
