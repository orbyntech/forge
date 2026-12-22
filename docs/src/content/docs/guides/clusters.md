---
title: Working inside a cluster
description: Create clusters and environments, group and drain nodes, move environments and nodes between clusters, and set a cluster's badge, from the console or the forge CLI.
sidebar:
  order: 6
---

This guide shows you how to create a cluster, organise its nodes and
environments, and move environments and nodes between clusters, from the
console and with `forge clusters`, `forge environments` and `forge nodes`.

Everything that runs in Forge runs in a cluster: a named group of nodes with
its own network, ingress and scheduling mode. Clusters let you keep, for
example, an EU edge and an office lab apart, each with its own access. For
the model behind it, see [Clusters](/docs/concepts/clusters/).

## Before you begin

- Creating and editing clusters and environments, and moving environments, needs
  `workspace.manage` (**Admin** or **Platform admin**).
- Moving a node needs `server.manage` on the node and `server.enroll` on both
  the old and the new cluster (**Operator** or higher).
- Deleting a cluster needs it to hold no environments.
- For the CLI: `forge` is installed and signed in. Commands take a cluster by
  id, name or abbreviation.

## Create a cluster

1. Open **Infrastructure → Clusters** and select **New cluster**. The
   **New cluster** page opens (`/clusters/new`).
2. Under **1. Name**, enter the **Cluster name** (letters, digits, spaces
   and `. _ -`, up to 63), an optional **Region / site** and an optional
   **Description**.
3. Under **2. Scheduling mode**, pick one. You cannot switch a Swarm cluster
   back to native:
   - **Native** (recommended): Forge runs each service on the nodes it
     picks, through the agent (`docker run`, systemd or the Windows service
     manager). Windows and Linux nodes can share the cluster. While it is
     empty, a native cluster can be converted to Swarm later.
   - **Swarm**: Forge sets up Docker Swarm, and Docker schedules container
     services. Linux nodes with Docker only. See
     [Run Docker Swarm](/docs/guides/docker-swarm/).
4. Under **3. Nodes**, pick enrolled nodes that are in no cluster yet, or
   add nodes later. The control-plane node takes part in every cluster.
5. Under **4. Cluster network**, leave the switch on to create the
   encrypted WireGuard network with its subnet and internal domain (see
   [Cluster network](/docs/guides/cluster-network/)), or turn it off and set
   it up later on the cluster's **Networking** tab.
6. Check the **Summary** and select **Create cluster**. The summary then
   lists each setup step as it runs. When every step succeeds the cluster
   page opens; if a step fails, select **Open the cluster** and redo it
   from **Settings**, **Nodes** or **Networking**.

   <!-- screenshot: the New cluster page with the four numbered sections and the Summary listing setup steps as they run -->

### Create a cluster with the CLI

`forge clusters create` makes an empty cluster from a JSON spec. Add nodes,
the network and environments afterwards. This suits scripted setups where
the console wizard is not available.

1. Write the spec. `mode` is `default` (native, the default) or `swarm`,
   and cannot change later:

   ```json
   {
     "name": "edge-eu",
     "description": "Edge nodes in the EU region",
     "abbr": "EU"
   }
   ```

2. Create the cluster and set its region:

   ```sh
   forge clusters create --file cluster.json
   forge clusters update edge-eu --region eu-west --yes
   ```

   `create` prints the new cluster:

   ```text
   abbr          EU
   created_at    2026-12-22 10:20:41 UTC
   description   Edge nodes in the EU region
   id            <cluster-id>
   mode          default
   name          edge-eu
   workspace_id  <workspace-id>
   ```

3. Check it in the list:

   ```sh
   forge clusters list
   ```

   ```text
   ID            NAME     ABBR  REGION   NODES  ENVIRONMENTS  SERVICES  DESCRIPTION
   <cluster-id>  edge-eu  EU    eu-west  0      0             0         Edge nodes in the EU region
   ```

4. Add nodes with an enrollment token for the cluster
   (`forge nodes enroll-token --cluster edge-eu`, see
   [Add nodes](/docs/guides/add-nodes/)), and set up the network with
   [`forge clusters network`](/docs/reference/cli/clusters/#forge-clusters-network-set).
   See the [cluster spec](/docs/reference/cli/clusters/#cluster-spec) for
   every field.

:::caution
`forge clusters update --file` replaces `name`, `description` and
`environment_id`: a field you leave out is cleared. Start from
`forge -o json clusters get <cluster> | jq '.result'` and change only what
you need. `--region` changes the region alone.
:::

The ingress is set up separately, on **Traffic → Ingress** (see
[Ingress](/docs/guides/ingress/#set-up-a-cluster-edge-group)).

Click a cluster's row on **Clusters** to open its page. The header has
**Add node** and **Upgrade agents**, which updates the outdated agents of the
cluster's nodes after a confirmation that names them. It is disabled, with the
reason in its tooltip, when every agent is current. The **CPU** and **Memory**
cards show the cluster's average over the last 24 hours. Its tabs:

| Tab | Shows |
| --- | --- |
| **Topology** | One column per node group, each node with its status, CPU and the service replicas on it (`web #2` is the second replica of `web`) |
| **Node groups** | One card per group: its tags, nodes with CPU, services with their replica count, total cores and memory, and **Drain** for every node in the group |
| **Nodes** | The cluster's nodes, nested by group, with CPU, memory, disk, tags and replicas |
| **Services** | The services in the cluster's environments, nested by project and environment |
| **Scheduling** | How the cluster places services, and the CPU, replicas and capacity of each group. Read-only |
| **Networking** | **Group connectivity** (switch to **Nodes** for node by node), the latest probe from each node; **Environment networks**; and the cluster network ([Cluster network](/docs/guides/cluster-network/)) |
| **Containers** | Every Docker container on the cluster's nodes, nested by node, with logs, shell, restart and **Adopt** |
| **Swarm** | The swarm (Swarm clusters only) |
| **Migrate** | **Convert to Swarm** for a native cluster (see [Run Docker Swarm](/docs/guides/docker-swarm/)) |
| **Settings** | Name, region, description, badge, environment, tags, the agent update window and **Delete cluster** |

The **Clusters** list shows each cluster's mode, region, nodes, environments,
services and node groups, with a health dot per node; filter it by **Mode**
and **Region**. The node count opens
**Nodes** filtered to the cluster (`/nodes?cluster=<cluster-id>`), and
`/services?cluster=<cluster-id>` and `/ingress?cluster=<cluster-id>` do the
same for services and ingress.

## Group a cluster's nodes

A node group is a set of nodes with the same `group:<name>` tag, for example
`group:app` or `group:edge`. Forge has no separate group object: the cluster
page groups its nodes by this tag, and nodes without one are listed as
**Ungrouped** (or **Nodes** when no node has a group). Groups only organise
the view; each service still runs on the nodes chosen in its placement.

1. Open the node and add the tag `group:<name>` under its tags, or run:

   ```sh
   forge nodes tags <node-name> --add group:app
   ```

   The CLI prints the node's tags after the change:

   ```text
   tags  group:app
   ```

2. Open the cluster. The node appears in the **app** column on **Topology**
   and in the **app** card on **Node groups**.

   ![A cluster's Topology tab with the app and edge node groups and the service replicas on each node](../../../assets/screenshots/clusters-topology.webp)

A node is in one group: if it has more than one `group:` tag, the first one
counts. A group keeps its colour on every page. **Add group** on the **Node
groups** tab stays disabled, because groups come from the tag.

To take a whole group out of placement, select **Drain** on its card. The
dialog names the nodes and the services that run on them. Placement then
skips those nodes, and movable services move to other nodes. Select
**Undrain** to use them again. You need `node.drain` on each node. Drain
before maintenance, so services move away before you stop the machine.

From the CLI, drain and undrain one node at a time. `drain` asks you to type
`yes` (`--yes` skips it):

```sh
forge nodes drain <node-name>
forge nodes undrain <node-name>
```

## Create an environment

An environment is one stage of a project, such as `test`, `staging` or
`production`; it runs in one cluster (see
[Projects, environments and services](/docs/concepts/projects-environments-services/)).
Every environment belongs to a project, so create the project first under
**Projects** if it does not exist.

1. Open **Projects**, open the project and select **+ Environment**.
2. Enter the **Name**, pick the **Cluster**, and tick **Protected** for a
   production-like stage. Optionally pick **Copy services from** to start
   with another environment's service definitions.
3. Select **Create**. The change is audited as `environment.create`.

From the CLI:

```sh
forge environments create shop-prod --project shop --cluster edge-eu --protected
```

The cluster's **Services** tab lists the services of its environments.

## Move an environment to another cluster

1. Open **Projects**, the project, and the environment.
2. On its **Settings** tab, select **Move…** next to **Target cluster**.
3. Pick the **Target cluster**, read **What happens** and select **Move**.

The environment moves with its services. You need `workspace.manage` on
both the environment and the target cluster. The move is audited as
`environment.move`. An environment always stays in a cluster.

From the CLI, the command asks you to type `yes` unless you pass `--yes`:

```sh
forge environments move shop-prod <target-cluster>
```

To move an environment to another project, select **Change…** next to
**Project** on the same tab (audited as `environment.set_project`).

:::note
A role on a cluster covers the cluster's nodes, not the environments placed in
it. Moving an environment therefore does not change who can deploy to it. See
[Authorization](/docs/concepts/authorization/#cluster-scope-and-environment-scope).
:::

## Move a node to another cluster

1. Open the node and select the **Settings** tab.
2. Under **Placement**, select **Move…** next to **Cluster**.
3. Check the dialog: it shows the move as *from → to*, what happens, and
   which services in the old cluster run on the node.
4. Select **Move node**.

Forge then hands the node over:

1. The node leaves the old cluster's network. Forge removes that cluster's
   network interface from the node in the background.
2. The node joins the new cluster's network and gets an address there.
3. Who can manage the node follows its cluster.

Services in the old cluster that pointed at the node must be moved or
updated.

There is no `forge nodes` command to move a node between clusters; use the
console.

:::caution
Forge refuses the move while the node is the old cluster's ingress edge.
The dialog shows which role blocks it. Move that role to another node first
on **Ingress** with the old cluster selected.
:::

## Set the cluster badge

1. Open the cluster and select the **Settings** tab.
2. Under **Badge**, upload a PNG, JPEG, WebP or SVG image (up to 128 KB;
   raster images are scaled to 128 px), or set up to four letters.
3. Select **Save changes**.

From the CLI, set the letters with `"abbr"` in the
[cluster spec](/docs/reference/cli/clusters/#cluster-spec) and
`forge clusters update <cluster> --file cluster.json`.

Without an image or letters, the initials of the name are used (`lab` shows
**LA**, `edge-eu` shows **EE**). The badge appears next to the cluster name
in the **Clusters** list.

## Delete a cluster

On the cluster's **Settings** tab, select **Delete cluster** under
**Danger zone**. A cluster that still has environments cannot be deleted:
the dialog lists them and stays disabled until you move them.

From the CLI, `forge clusters delete` asks you to type the cluster as you
gave it; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)):

```text
$ forge clusters delete edge-eu
Delete cluster edge-eu on <forge-url>?
Type `edge-eu` to confirm:
```

## Verify

- The cluster appears on **Infrastructure → Clusters** and in
  `forge clusters list`.
- A node tagged `group:<name>` appears under that group on the cluster's
  **Topology** and **Node groups** tabs.
- A moved environment's page names its new cluster.
- A moved node is listed on **Nodes** filtered to the new cluster and gets an
  address on the cluster's **Networking** tab.

## Common mistakes

- **Choosing Swarm without a reason.** A Swarm cluster cannot go back to
  native, and it runs Linux container services only. Start native; an empty
  native cluster can still be converted.
- **Expecting node groups to place services.** Groups only organise the
  view. Placement follows each service's own node selection.
- **Giving a node two `group:` tags.** Only the first one counts.
- **Moving a node that is the ingress edge.** Move the edge role first.
- **Updating a cluster from a partial spec.** `--file` clears `description`
  and `environment_id` when you leave them out.
- **Expecting a cluster role to cover its environments.** Bind roles on the
  environment, its project or the workspace for deploy rights.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `409` when moving an environment | The target cluster already has an environment with that name | Rename one of them with **Rename** on the environment's **Settings** tab |
| **Move node** is refused with an edge message | The node is the old cluster's ingress edge | Move that role to another node first |
| `403` when moving a node | You lack `server.enroll` on the old or new cluster | Ask for **Operator** on both clusters |
| **Delete cluster** stays disabled, or `forge clusters delete` exits with `7` | The cluster still has environments | Move them with **Move…** next to **Target cluster** on each environment's **Settings** tab, or `forge environments move` |
| A node is under **Ungrouped** | It has no `group:` tag, or the tag has no name after the colon | Add `group:<name>` to the node's tags |
| **Upgrade agents** is disabled | Every agent is current, or the outdated ones need a reinstall | Read its tooltip; see [Update agents](/docs/guides/update-agents/) |
| `forge clusters create` exits with `2` (`invalid_body`) | The spec has an unknown field, a bad name or abbreviation | Check it against the [cluster spec](/docs/reference/cli/clusters/#cluster-spec) |
| `forge clusters get` exits with `2` | The name or abbreviation matches more than one cluster | Use the cluster id from `forge clusters list` |
| A cluster operator cannot deploy to an environment in it | Cluster bindings do not cover environments | Bind the role on the environment, its project or the workspace |

## Next steps

- [Cluster network](/docs/guides/cluster-network/)
- [Ingress](/docs/guides/ingress/)
- [Roles and access](/docs/guides/roles-and-access/)
- [Add nodes](/docs/guides/add-nodes/)
