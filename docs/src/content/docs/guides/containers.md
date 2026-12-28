---
title: Containers
description: Find, start, stop, inspect and open a shell in Docker containers on a node, from the console or the forge CLI.
sidebar:
  order: 5
---

This guide shows you how to work with the Docker containers that already run
on your nodes: find them, start and stop them, read their logs, open a shell
inside one and look at its configuration. To run a new container, see
[Create a container](/docs/guides/create-container/) or
[Deploy a compose stack](/docs/guides/compose-stacks/). For images, volumes
and networks, see [Docker images, volumes and networks](/docs/guides/docker-resources/).

## Before you begin

- **A Linux node with Docker.** The node runs **Docker Engine**, installed
  from the [App Store](/docs/guides/app-store/) or by hand, and its agent is
  online. Container management is not supported on Windows nodes.
- **A current agent** for container shells. The shell runs through the
  node's agent, which must report `container_exec`. Update older agents from
  **Admin → Updates** (the **Agents** panel); see
  [Update agents](/docs/guides/update-agents/).
- **Permissions** on the node (or on its cluster, which covers its nodes):

  | Task | Cedar action | Roles |
  | --- | --- | --- |
  | List containers, open a container, read logs, sample CPU and memory | `server.manage` | **Operator**, **Admin**, **Platform admin** |
  | Start, stop, restart, remove a container | `container.manage` | **Operator**, **Admin**, **Platform admin** |
  | Open a shell inside a container | `container.exec`, with an MFA-verified session | **Operator**, **Admin**, **Platform admin** |
  | Reveal environment values | `container.inspect_env`, with an MFA-verified session when MFA is required | **Operator**, **Admin**, **Platform admin** |

  A **Viewer** or **Developer** sees the node but not its containers.

## Steps

### 1. Find the container

You start every task from the container list, because it shows which node a
container runs on and whether it runs.

**In the console**

1. Choose where to look:
   - **One node:** open **Infrastructure → Nodes**, select the node, then the
     **Docker** tab. The **Containers** sub-tab opens.
   - **Every node:** open **Infrastructure → Docker**. It lists the
     containers of every Docker node you may manage, grouped by node.
   - **One cluster:** open the cluster and select its **Containers** tab.

   Each node's header shows how many of its containers run. A node with
   Docker but no containers shows **No containers**.
2. Type in the search box to narrow a long list. In a node's **Docker** tab
   it matches the name, the image, the state and the compose project; in the
   other lists, the name and the image (and in a cluster, the node). Those also have state buttons and
   **Filters**.
3. Read the **Ports** column. Each published port is a chip: the node's port,
   then `→` and the container's port when they differ.
   - Select a TCP port to open it in a new browser tab.
   - A lock marks a port that only the node itself can reach. It is not a
     link, and neither is a UDP port.
   - A port that is not published shows as **internal** when the container
     publishes none.

   Hover over the cell, or move the keyboard focus to it, to see every port
   with its full address (`<ip>:<port>`), the container port it leads to and
   who can reach it. You can copy each address there.
4. Select an image to copy its full reference. Hover over it or focus it to
   see its size, when it was built, its id and digest, and how many containers
   on the node use it.

In a node's **Docker** tab, containers of one compose project are listed
together, with the project in the **Compose** column. The **CPU / memory**
column takes a sample only when you ask for it, so the list stays fast.

![A node's Docker tab on the Containers sub-tab, with containers grouped by compose project and their published ports as chips](../../../assets/screenshots/containers-docker-compose-grouped.webp)

**With the CLI**

`forge docker ps` asks each node's agent for its containers and prints one
table. It needs no Docker Engine API endpoint.

```sh
# Every container you may see
forge docker ps

# Only the nodes of one cluster, or one node
forge docker ps --cluster <cluster-name>
forge docker ps --node lab-c
```

Expected output (the ID column is cut to 12 characters, as `docker ps` does):

```text
NODE   ID            NAME                     IMAGE                                STATE    STATUS
lab-b  3f9a1c0d2e7b  forge-app-prod-api       registry.example.com/shop/api:1.5.0  running  Up 3 hours
lab-c  b81d44e09c12  forge-app-prod-web       registry.example.com/shop/web:2.0.1  running  Up 3 hours
lab-c  0c55e7a1f390  redis                    redis:7-alpine                       exited   Exited (0) 2 days ago
not read: lab-d: agent offline
```

A node that does not answer in time does not fail the command. The table
shows the others, and a `not read: <node>: <error>` line on standard error
names the missing node. Add `-o json` to get the full container ids.

### 2. Start, stop, restart or remove it

**In the console**

1. Open the container's row menu at the end of its row.
2. Select **Start**, **Stop**, **Restart** or **Remove**.

The action runs as an `agent.command` job on the node. The console waits up
to 25 seconds for the result and then updates the **State** column.

:::caution
**Remove** deletes the container and its writable layer. If Forge manages the container (a service or a stack), the next deploy
creates it again; remove it through its service or stack instead.
:::

**With the CLI**

`forge` has no typed command for container start and stop. Call the same
endpoint the console uses with [`forge api request`](/docs/reference/cli/api/#forge-api-request).
The path needs the node's id, which `forge nodes list -o json` shows.

```sh
# Restart a container on a node
forge api request POST /api/v1/servers/<node-id>/containers \
  --body '{"op": "restart", "id": "<container-name-or-id>"}' --yes
```

`op` is one of `start`, `stop`, `restart` or `remove`. The answer carries
the `job_id`, the job's `status` and, when the node answered within 25
seconds, its `result`.

Why: every change goes through a job so it is authorized at each step and
written to the audit log, whichever way you start it.

### 3. Open the container's page

Select the container's name. The page has four tabs:

| Tab | What you see |
| --- | --- |
| **Overview** | Live CPU, memory and network use, and **Resource history** charts for **1 h**, **6 h**, **24 h** or **7 d** (per minute up to two days, hourly beyond, with the restart count when it is not zero). **Mounts**: type, source, target, and read-only or read-write. **Details**: the owning service or stack, its project and environment, node, health, restart policy, and start and creation times. **Ports**: one row per mapping, with where it listens and a link for published TCP ports. **Networks**, with the container's IP on each |
| **Logs** | The container's output: stored lines, or live from the node |
| **Environment** | The names of the container's environment variables, and **Reveal values** |
| **Labels** | Every Docker label, filtered by who set it: Forge, Compose or something else |

The entrypoint and command are not shown, because their arguments can hold
passwords.

A note above the tabs says why a container is not running (its exit code, or
that Docker keeps restarting it). A container that Forge does not manage has
an **Adopt** button there.

Containers that Forge created for a service are named
`forge-app-<environment>-<service>`. Their **Overview** tab links to that
service, and the service's **Replicas** card links back to the container.

![A container page's Overview tab with the live use, resource history, mounts, details, ports and networks](../../../assets/screenshots/containers-container-overview.webp)

### 4. Read its logs

Select the **Logs** tab. The output shows as a console, with the newest line at
the bottom. It stays on the newest line until you scroll up; **Newest** takes
you back. Warnings and errors are coloured, and so are lines that carry
terminal colours. The filter box searches every line that is loaded, **Copy**
and **Download** take the lines that match, and the sun or moon button switches
the console between light and dark.

- **Stored** shows the output Forge keeps in the analytics database, so you
  can read lines from before the last restart. **Load older lines** is at the
  top of the console. Forge keeps output only for
  container services with **Collect output in Forge** turned on in their
  settings. **Open in Logs** searches the same lines on the **Logs** page,
  next to other containers' output.
- **Live** reads the output from the node. Pick how many lines to load first
  (100, 500, 2,000 or 5,000). With **Follow** on, new lines arrive every two
  seconds, also while the container is stopped, started or restarted.

When nothing is stored, the tab opens on the live output and a note says why:
collection is off for the service, or the container belongs to a stack or is
not managed by Forge. See
[Container log collection](/docs/concepts/container-logs/).

### 5. Open a shell inside it

1. Make sure the container is running. A shell needs a running process to
   attach to.
2. Select **Terminal** at the top of the container page.

Forge starts `bash` (or `sh` when the image has no bash) as the image's
default user, in the terminal dock at the bottom of the page. Resizing the
dock resizes the shell. The session stays open while you move to other pages
and can pop out into its own window. When the shell ends, the dock shows its
exit code.

No SSH account or password is involved: Forge signs a request for this one
container, the node's root helper checks the signature and starts a Docker
exec, and the agent relays the bytes. See
[Container shells](/docs/concepts/container-shells/) for the full path.

:::caution
A shell inside a container runs as the container's user, usually root. In a
container that runs privileged, mounts the Docker socket or mounts host
folders writable, that is a path to root on the node. Opening one needs an
MFA-verified session. Grant **Operator** on a node only to people you would
give that shell to. Every shell is audited as `container.exec`.
:::

### 6. Reveal environment values

Inspecting a container returns variable *names* only, because values often
hold secrets. Reveal the values only when you need them.

**In the console**

1. Select the **Environment** tab. Filter by name, and, when Forge sealed
   secrets for the service, choose **All**, **Hide sealed** or **Only
   sealed**.
2. Select **Reveal values**. Complete the MFA check when Forge asks for it.
3. Select **Hide values** when you are done. Values are also cleared when you
   leave the tab.

Secrets that Forge sealed for its own services stay `<sealed>`. Without
`container.inspect_env` the button is disabled and says why.

**With the CLI**

```sh
# The container's configuration, variable names only
forge docker inspect lab-c forge-app-prod-web

# With the values (container.inspect_env, MFA when required)
forge docker inspect lab-c forge-app-prod-web --reveal-env
```

The reveal is audited as `container.env.reveal`. The values are never stored
with the job, and the CLI keeps the command's output out of its local
[history](/docs/reference/cli/history/).

### 7. Manage compose projects on the node

The **Containers** panel has a second view, **Compose**. It lists:

- **Forge stacks**: the stacks Forge deployed on the node.
- **Other compose projects**: projects started outside Forge, for example
  before the agent was installed. Forge finds them from the
  `com.docker.compose.*` labels Docker Compose puts on each container.

Expand a project to see its containers with their usual actions, or use the
project's row menu to **Start all**, **Stop all** or **Restart all**.

:::note
These buttons act on the containers one at a time in list order, not in
Compose's `depends_on` order, so a service can start before what it depends
on. When the order matters, run `docker compose start` on the node. Forge
does not read or change the compose files of other projects; to manage such
a container with Forge, [adopt it as a service](/docs/guides/adopt-container/).
:::

**Create** in the panel offers **Create container** and **Create from
Compose**. Container packages from the App Store, such as SQL Server and
RustFS, appear in the list too.

## Verify

- After **Start** or **Stop**, the **State** column shows the new state, and
  `forge docker ps --node <node-name>` shows it in `STATE`.
- **Observe → Jobs** lists the `agent.command` job as `succeeded`.
- **Observe → Audit log** lists the action, for example `container.exec`
  for a shell or `container.env.reveal` for revealed values.

## Troubleshooting

### Common mistakes

- **Removing a container Forge manages.** It comes back on the next deploy,
  and the service or stack shows a missing instance until then. Stop or take
  down the service or stack instead.
- **Expecting to reach an internal port from your desk.** Ports that a
  Forge service or stack publishes bind to the node's internal address
  unless marked public. Use an [ingress site](/docs/guides/ingress/) or a
  [port tunnel](/docs/guides/port-tunnels/).
- **Using Restart all for a project with dependencies.** It ignores
  `depends_on`. Use `docker compose restart` on the node, or deploy the stack
  again from Forge.
- **Opening a shell in a stopped container.** The shell closes at once.
  Start the container first, or read the **Logs** tab to see why it stopped.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Create** is disabled with "Install Docker Engine on this node first" | Docker is not installed | Install **Docker Engine** from the App Store |
| Row actions are refused with `403` | You lack `container.manage` | Ask for **Operator** on the node or its cluster |
| "Another container action is running" | One container action runs at a time on the page | Wait for it to finish |
| **Open shell** fails with `403` | You lack `container.exec` | Ask for **Operator** on the node or its cluster |
| **Open shell** fails with `container shells need a current agent` (`agent_update_required`) | The node's agent predates agent-path shells, or the node is not Linux | Update the agent from **Admin → Updates** |
| **Open shell** fails with ``command `container_exec` is not allowed by this agent's local policy`` | The node was enrolled before container shells; updates do not turn them on | Add `"container_exec"` to `allowed_commands` in the agent's `agent.toml` and restart the agent. See [Configuration](/docs/reference/configuration/#agent-agenttoml) |
| **Open shell** fails with `the agent did not answer: update the agent` | The agent did not take the request within 15 seconds | Update the agent, and check that the node is online |
| **Open shell** fails with `container shell is not supported on Windows nodes` | Windows node | Not supported |
| **Open shell** fails with `this node already has 8 open container shells` | A node runs at most eight container shells, and you can hold at most eight | Close a shell under **Remote sessions** |
| The shell closes at once | The container is not running, or its image has neither `bash` nor `sh` | Start the container; for images without a shell, use **Logs** |
| **Reveal values** is refused | MFA is required and the session is not verified, or the node's agent is too old (`agent_update_required`) | Verify with MFA; update the agent |
| `forge docker ps` prints `not read: <node>: …` | That node's agent did not answer | Check the node is online; the other nodes are still listed |

## Next steps

- [Docker images, volumes and networks](/docs/guides/docker-resources/)
- [Create a container](/docs/guides/create-container/)
- [Deploy a compose stack](/docs/guides/compose-stacks/)
- [`forge docker` reference](/docs/reference/cli/docker/)
- [REST API: Containers](/docs/reference/rest-api/#containers)
