---
title: Deploy a service from YAML
description: Plan, apply, follow, approve and roll back a release of a service from a forge.deploy.yaml document, in the CLI or the console.
sidebar:
  order: 7
---

This guide shows you how to describe a release of a service in a
`forge.deploy.yaml`, check what it will do, roll it out without downtime,
approve gated steps and roll back. Each apply creates a numbered release, so
you can always see what ran and go back to it. For how rollouts, slots and
strategies work, see [Deployments and releases](/docs/concepts/deployments/).

## Before you begin

- **Permissions:**

  | Task | Cedar action | Roles |
  | --- | --- | --- |
  | Plan, apply, redeploy, roll back, pause, resume and abort | `deploy` on the service, or on its environment when the document creates the service | **Developer**, **Operator**, **Admin**, **Platform admin** |
  | A placement that adds or removes nodes | `server.manage` on each of those nodes | **Operator**, **Admin**, **Platform admin** |
  | Container volumes outside the app folder | `stack.privileged`, with an MFA-verified session when MFA is required | **Admin**, **Platform admin** |
  | Approve or reject a gated step | `deploy.approve`, and another person than the one who started the deployment | **Operator**, **Admin**, **Platform admin** |

- **Nodes.** Linux nodes with a connected agent; Debian and Ubuntu are
  tested. Containers need Docker Engine; Forge installs it on the first
  deploy when it is missing. Windows nodes are not supported.
- **An environment** for the service, for example `staging`. See
  [Projects, environments and services](/docs/concepts/projects-environments-services/).
- **An endpoint** that routes to the service, for any strategy that runs two
  copies side by side (`rolling` with start-first, `blue-green`, `canary`).
  Edge nodes must reach the service's nodes on TCP 20000–29999. Without an
  endpoint, use `strategy.replacement: stop-first` or `type: recreate`. See
  [Sites and DNS](/docs/guides/sites-and-dns/).
- **The CLI**, signed in, for the CLI steps. See
  [CLI reference](/docs/reference/cli/).

## Steps

### 1. Write the document

Write `forge.deploy.yaml` next to your code:

```yaml
apiVersion: forge/v1
kind: Deployment
metadata:
  name: web
  environment: staging
spec:
  runtime: container
  artifact:
    image: ghcr.io/<org>/web:1.4.2
  template:
    ports: ["8080:80"]
  placement:
    nodes: [<node-1>, <node-2>]
  strategy:
    type: rolling
  health:
    checks:
      readiness:
        - name: http
          probe: { type: http, port: 8080, path: /healthz }
```

- `metadata.name` is the service. If it does not exist yet in the
  environment, the apply creates it.
- `artifact.image` is what the release runs. Forge pins the tag to a digest
  on the first pull, so a redeploy of this release runs the same bytes.
- `health.checks.readiness` decides when a new copy may take traffic. Without
  it, a broken release can go live. Its port is the one on the node: 8080 with
  `8080:80`. In a [slot](/docs/concepts/deployments/#slots) Forge asks the
  slot's own port instead.

Every field is listed in [Deployment YAML](/docs/reference/deployment-yaml/).
Put secret values on the service (its environment variables), never in the file;
list only their names under `spec.secrets`.

### 2. Check the document

```sh
forge deploy validate -f forge.deploy.yaml
```

`validate` checks the schema, the artifact and the rollout policy, with the
target environment's `overrides` entry merged in. It does not check that the
environment, nodes or secrets exist; the plan does. It needs only a sign-in,
so you can run it in CI before anyone reviews the change.

### 3. See the plan

```sh
forge deploy plan -f forge.deploy.yaml
```

Nothing starts. The plan shows the release number, the artifact, the nodes,
whether the rollout causes downtime and every step:

```text
Service      web in staging
Release      8  ghcr.io/<org>/web:1.4.2
Strategy     rolling, side by side
Nodes        <node-1>, <node-2>
Downtime     no

Steps
   1. start the release on <node-1> (slot b)
   2. wait until <node-1> (slot b) is ready and stable
   3. route traffic: <node-1> slot b 100%, <node-1> slot a 0%
   ...
```

Read **Downtime** before you apply. `yes` means some moment has no copy
serving traffic. If Forge refuses the plan, the message says why and what to
change, and the command exits `2`.

### 4. Apply it and follow the rollout

```sh
forge deploy apply -f forge.deploy.yaml --wait
```

With `--wait`, the CLI prints the plan, then the rollout's events on standard
error as they happen, then the deployment's row:

```text
Deployment <deployment-id>
· starting release 8 on <node-1> (slot b)
· <node-1> (slot b) is ready
· route traffic: <node-1> slot b 100%, <node-1> slot a 0%
· stopped <node-1> (slot a)
...
· release 8 is live
ID               RELEASE  FROM  KIND  STRATEGY  STATE      STEP  ERROR
<deployment-id>  8        -     -     -         succeeded  -     -
```

Lines start with `·` (information), `!` (a warning) or `✗` (an error). The
command exits `0` when the release is live, `10` when the rollout failed, was
aborted or was rolled back, and `8` when `--timeout` (minutes, default `60`)
passes first; the rollout goes on in Forge after a timeout.

To use the same file for another environment, add `--environment prod`; that
environment's `spec.overrides` entry is merged in.

Every apply, redeploy and rollback appears in the deployments feed with the
source **Release**: on **Overview → Recent deployments**, on the project's
**Activity** tab and on the environment's **Deployments** tab. Select the row
to open the rollout with its steps and events, updated live. See
[Every deploy in one feed](/docs/concepts/deployments/#every-deploy-in-one-feed).

### 5. Approve a gated step

When the strategy includes an approval, the rollout stops and the CLI prints
`! waiting for approval: forge deploy approve <deployment-id>`. A second
person with `deploy.approve` decides:

```sh
forge deploy approve <deployment-id>
forge deploy reject <deployment-id>
```

You cannot approve your own deployment. This is the point of the gate: a
second person looks at the canary before it takes all traffic.

### 6. Hold or stop a rollout

```sh
forge deploy pause <deployment-id>    # hold before the next step
forge deploy resume <deployment-id>
forge deploy abort <deployment-id>    # stop; new copies that never took traffic are removed
```

### 7. Roll back

```sh
# The release before the current one
forge deploy rollback web -n staging --wait

# A given release
forge deploy rollback web -n staging --to 6 --wait

# Roll a release out again, with its own strategy
forge deploy redeploy web 7 --wait
```

:::caution
A rollback restores the service's definition, artifact and environment. It
does not undo database migrations or data the newer release wrote. Keep
schema changes backward compatible.
:::

### Do the same in the console

1. Open the service page: **Workloads → Services**, then the service.
2. Select the **Deployments** tab. It lists every deploy of the
   service. Below it, **Releases** names the current release and lists the
   earlier ones, and **Copies** shows each node's slots, release and traffic
   weight once a release runs.
3. Select **Apply YAML**, paste the document and select **Plan**. Review
   **Service**, **Environment**, **Release**, **Strategy**, **Downtime**,
   **Nodes** and **What happens**.
4. Select **Apply**. The deployment opens in a drawer with its **Steps** and
   **Events**, updated live.
5. In the drawer, use **Approve** or **Reject** when the deployment waits for
   an approval (shown only to people who may approve), and **Pause**,
   **Resume** or **Abort** while it runs.
6. To go back, select **Roll back** in **Releases**, or **Roll out again** on
   one of its rows.

Select a deploy to open its drawer, or a release number to
see the YAML it was made from.

![The Apply YAML drawer of the storefront service after Plan: the summary shows the rolling strategy, Downtime no, and the numbered What happens steps](../../../assets/screenshots/deploy-with-yaml-plan.webp)

![The deployment drawer of a canary release waiting at its approval gate, with its Steps, Events and the Approve and Reject buttons](../../../assets/screenshots/deploy-with-yaml-canary-drawer.webp)

## Verify

- `forge deploy apply --wait` exits `0` after the line `· release <n> is live`.
- `forge deploy slots web -n staging` prints `Current release <n>` and shows
  the new release with weight `100` on every node:

  ```text
  Current release 8
  NODE                                  SLOT  RELEASE  WEIGHT  STATE  PORTS
  01900000-0000-7000-8000-000000000022  b     8        100     ready  {"8080":20011}
  01900000-0000-7000-8000-000000000023  b     8        100     ready  {"8080":20011}
  ```

  `NODE` is the node's id; `PORTS` maps each service port to the port this
  copy listens on. A copy that is out of traffic shows weight `0`, and a
  stopped one `stopped`.

- `forge deploy history web -n staging` shows the deployment as `succeeded`.
- `forge deployments list --service <service-id>` lists it with `SOURCE`
  `release`.
- The service page shows its health as healthy on each node.

## Troubleshooting

### Common mistakes

- **No endpoint for a side-by-side strategy.** The new copy starts on a
  slot port only an endpoint routes to; the plan refuses it. Add an endpoint,
  or use stop-first. For a private API, add
  [an endpoint only your network reaches](/docs/guides/ingress/#serve-an-endpoint-only-inside-your-network).
- **No readiness check.** Forge cannot tell a broken release from a good
  one and moves traffic anyway. Add `health.checks.readiness`.
- **Secrets in the document.** The document is stored with the release and
  shown in the console. Set secrets on the service and list only names.
- **Approving your own deployment.** Not allowed; ask a colleague with
  `deploy.approve`.
- **Expecting a rollback to undo data.** It only swaps the code and
  definition.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| `… starts the new release next to the old one on other host ports, which only a Forge endpoint routes to` | Side-by-side strategy without an endpoint | Add an endpoint that targets the service, or set `replacement: stop-first` or `type: recreate` |
| `stop-first with one node would take every running copy down at once` | Stop-first covers every node | Add a node, lower `batchSize`, use start-first behind an endpoint, or set `strategy.allowDowntime: true` |
| `<node> offline; bring it back or change the placement` | A node of the placement is offline | Bring the agent back, or change `placement` |
| ``secret `X` is not set on the service`` | `spec.secrets` names a secret the service does not have | Set it on the service, then apply again |
| Exit `7`, `the service already has a deployment running` | One deployment per service at a time | Wait, or abort the running one |
| `… did not become ready and stable within 300s: …` | The new copy fails its readiness checks | Read the failing check in the message, fix the release, or raise `health.startupTimeout` |
| `… cannot probe copies: update its agent` | The node's agent is too old | [Update the agent](/docs/guides/update-agents/) |
| `someone other than its author approves a deployment` | You started the deployment | Ask another person with `deploy.approve` |
| `edge … cannot connect to the new copy on node … at …` | The edge cannot reach the new copy's port. No traffic was moved to it, and the old copy still serves | Open TCP 20000–29999 from the edge to the node, then deploy again |
| `could not check that edge … reaches the new copy`, as a warning | The edge's agent is too old for the check, or did not answer. The rollout goes on | [Update the agent](/docs/guides/update-agents/) on the edge |
| `… is too old to split a path rule's traffic between two releases` | A canary behind a path rule, on an edge with an older agent. Nothing was started | Update the agent on that edge, or use `type: blue-green` |
| `… the container keeps ending and restarting (exit code 1); see its logs` | The program ends right after it starts | Read the container's logs, fix the release and deploy again |
| The deployment ends `rolled_back` | It failed after the new release took traffic or replaced the old copy | Read the error with `forge deploy status <id>`; the automatic rollback is listed in the history |
| Exit `8`, `the deployment is still …; follow it with …` | `--timeout` passed | Follow it with `forge deploy status <id> --follow` |

## Next steps

- [Deploy from CI](/docs/guides/deploy-from-ci/)
- [Deployment YAML](/docs/reference/deployment-yaml/)
- [`forge deploy`](/docs/reference/cli/deploy/)
- [Health checks](/docs/guides/health-checks/)
