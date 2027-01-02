---
title: Docker images, volumes and networks
description: Pull, tag, push, prune and remove Docker images, volumes and networks on a node, and read its Docker events and disk use, from the console or the forge CLI.
sidebar:
  order: 6
---

This guide shows you how to manage the Docker objects of one node: images,
volumes, networks, recent daemon events and disk use. You do it from the
node's **Docker** tab or with `forge docker`. For containers, see
[Containers](/docs/guides/containers/).

## Before you begin

- **A Linux node with Docker.** The node runs **Docker Engine**, installed
  from the [App Store](/docs/guides/app-store/), and its agent is online.
  Windows nodes are not supported.
- **No Docker TLS endpoint is needed.** The node's root helper runs each
  operation; the agent never gets the Docker socket.
- **Permissions** on the node (or its cluster):

  | Task | Cedar action | Roles |
  | --- | --- | --- |
  | See images, volumes, networks, events and disk use; inspect any of them | `server.manage` | **Operator**, **Admin**, **Platform admin** |
  | Pull, tag, remove and prune images | `docker.image.manage` | **Operator**, **Admin**, **Platform admin** |
  | Push images | `registry.manage` on the workspace, with an MFA-verified session when MFA is required | **Admin**, **Platform admin** |
  | Create, remove and prune volumes | `docker.volume.manage` | **Operator**, **Admin**, **Platform admin** |
  | Create, remove, connect, disconnect and prune networks | `docker.network.manage` | **Operator**, **Admin**, **Platform admin** |

  Seeing environment values in an image's details also needs
  `container.inspect_env`.

- **For pushes:** a [registry added in Forge](/docs/guides/registries/) for
  the image's host, with pushes allowed.

## Steps

### 1. Open the node's Docker tab

1. Open **Infrastructure → Nodes** and select the node.
2. Select the **Docker** tab, then a sub-tab: **Containers**, **Images**,
   **Volumes**, **Networks**, **Events** or **Disk**.

The sub-tab is part of the page address, so you can bookmark or share a link
to it.

With the CLI, every command takes the node first, by id, host name or name:

```sh
forge docker images <node-name>
forge docker volumes <node-name>
forge docker networks <node-name>
```

![A node's Docker tab on the Images sub-tab, with the All, Dangling and Unused filters and unused badges on images no container uses](../../../assets/screenshots/docker-resources-images.webp)

### 2. Pull an image

Pull an image before you need it, for example before a maintenance window,
so a later deploy does not wait for the download.

**In the console**

1. On **Images**, select **Pull image**.
2. Enter a reference such as `nginx:1.27`, `ghcr.io/<org>/app:1.2` or
   `repository@sha256:<digest>`. Without a tag, Docker uses `:latest`.
3. Confirm. The pull runs as a job; the toast's **Follow job** opens its live
   log.

**With the CLI**

```sh
# Queue the pull and return
forge docker image pull <node-name> nginx:1.27

# Wait for it to finish (exit 10 if it fails; --timeout is in seconds, default 900)
forge docker image pull <node-name> nginx:1.27 --wait
```

Without `--wait`, the command prints the queued `docker.op` job (its `id`,
`kind` and `status`). With `--wait`, it prints the finished job.

Private images use the credentials of the registry added in Forge for the
image's host. You never pass credentials to the pull; the server refuses
them.

### 3. Find images you can remove

On **Images**, filter by tag, id or digest, and narrow the list:

- **Dangling**: untagged layers left by rebuilds and re-pulls.
- **Unused**: no container uses the image, running or stopped. These carry
  an **unused** badge.

Hover the **Containers** count to see which containers use an image.

With the CLI:

```sh
forge docker images <node-name>
```

```text
ID            TAGS                    SIZE       CREATED
3b25b682ea82  nginx:1.27              192004242  1733270400
9a1f2e7c4d10  <none>:<none>           74512384   1730592000
```

`SIZE` is in bytes and `CREATED` is the Unix time in seconds, as Docker
reports them. Use `-o json` to see each image's `containers`, `used_by` and
`dangling` fields.

### 4. Inspect, tag, push or remove an image

Open an image's row menu:

- **Inspect** shows tags, digests, platform, entrypoint and command, ports,
  volumes, environment, labels and layers. **Raw JSON** shows the full
  document, with **Copy JSON**. Environment values show **hidden** unless you
  have `container.inspect_env`, because build-time secrets often end up
  there.
- **History** lists the layers the image was built from.
- **Tag…** adds a name (repository and tag) to the image. The image itself
  does not change.
- **Push…** uploads a tag to its registry. It works only when the tag's host
  has a registry in Forge that allows pushes.
- **Remove…** deletes the image. It refuses an image a container uses unless
  you turn on **Force**.

To remove several unused images, tick their check boxes and select
**Remove**. Images in use cannot be selected.

With the CLI:

```sh
forge docker image inspect <node-name> nginx:1.27
forge docker image history <node-name> nginx:1.27

# Tag a local image for a private registry, then push it
forge docker image tag <node-name> api:1.4 registry.example.com/team/api 1.4
forge docker image push <node-name> registry.example.com/team/api:1.4 --wait

# Remove an image (asks you to type the image to confirm)
forge docker image remove <node-name> nginx:1.25
```

`forge docker image remove` asks you to retype the image at the terminal:

```text
Remove image nginx:1.25 from lab-c?
Type `nginx:1.25` to confirm: nginx:1.25
```

`--yes` does not skip this question, and it cannot be answered through a
pipe. See [Deletes need a typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation).

### 5. Prune unused images

Pruning frees disk space that old images hold.

1. On **Images**, select **Prune**.
2. Leave **Also remove unused tagged images** off to remove only dangling
   images. Turn it on to remove every image no container uses.
3. Confirm with **Prune dangling** (or **Prune all unused**).

With the CLI (type the node name when asked):

```sh
forge docker image prune <node-name>          # dangling images
forge docker image prune <node-name> --all    # every unused image
```

:::caution[Prunes are host-wide]
Every prune acts on the whole node, not only on what Forge created. It
removes every unused resource of its kind on that host, including those of
containers and tools Forge does not manage. Forge's own networks are kept,
and named volumes are never pruned. The confirmation dialog says so.
:::

### 6. Manage volumes

**In the console**

- **Create volume** takes a name and optional labels, one `key=value` per
  line. It creates a local volume.
- **Remove…** deletes the volume and its data. **Force** removes it even
  while a container uses it.
- **Prune** deletes anonymous volumes no container uses.

Volumes Forge created carry a **Forge** badge and cannot be selected for bulk
removal, because a stack or service still owns them.

**With the CLI**

The CLI can also create a volume on an NFS or CIFS share, which the console
cannot.

```sh
# A local volume with a label
forge docker volume create <node-name> app-data --label team=web

# An NFS volume
forge docker volume create <node-name> shared --nfs-server 192.0.2.20 --nfs-path /exports/shared

# A CIFS volume; the password comes from standard input, never a flag
printf '%s' "$CIFS_PASSWORD" | forge docker volume create <node-name> files \
  --cifs-server 192.0.2.21 --cifs-share files --cifs-user <user> --cifs-password-file -

# Inspect, remove (type the volume name) and prune (type the node name)
forge docker volume inspect <node-name> app-data
forge docker volume remove <node-name> app-data
forge docker volume prune <node-name>
```

```text
$ forge docker volumes lab-c
NAME              DRIVER  SCOPE  MANAGED  CREATED
app-data          local   local  no       2026-11-14T10:02:11Z
forge-prod-db     local   local  yes      2026-11-02T08:40:57Z
```

`MANAGED` is `yes` for volumes labelled `forge.managed=true`.

:::caution
Removing or pruning volumes deletes their data for good. Take a copy first
if you might need it.
:::

### 7. Manage networks

**In the console**

1. On **Networks**, select **Create network**.
2. Enter a **Name** (not `bridge`, `host`, `none`, `ingress` or `forge-*`),
   choose the **Driver** (`bridge` or `overlay`), and optionally a **Subnet**
   (CIDR) and **Gateway** inside it.
3. Turn on **Internal** for a network with no route to outside networks, and,
   for an overlay network, **Attachable** so standalone containers may join.
4. Use the row menu to **Inspect**, **Connect container…**, **Disconnect
   container…** or **Remove…**. **Prune** removes custom networks with no
   containers attached.

**With the CLI**

```sh
forge docker network create <node-name> backend --subnet 192.0.2.0/26 --gateway 192.0.2.1 --internal
forge docker network connect <node-name> backend <container>
forge docker network disconnect <node-name> backend <container>
forge docker network remove <node-name> backend      # type the network name
forge docker network prune <node-name>               # type the node name
```

```text
$ forge docker networks lab-c
ID            NAME         DRIVER  SCOPE  SUBNETS        CONTAINERS  PROTECTED
5e0c1a2b3d4f  bridge       bridge  local  172.17.0.0/16  1           yes
8a7b6c5d4e3f  backend      bridge  local  192.0.2.0/26   0           no
```

:::note
Docker's own networks (`bridge`, `host`, `none`, `ingress`,
`docker_gwbridge`) and Forge's networks (`forge-*`, or labelled
`forge.managed=true`) show a **protected** badge. They cannot be removed,
connected or disconnected here, and `forge.*` labels are reserved.
:::

### 8. Read events and disk use

- **Events**: choose **5m**, **1h** or **24h**. Events are listed newest
  first and refresh every 15 seconds; **Refresh** reads them now. Use it to
  see what happened on the node, for example which image was pulled or which
  volume was destroyed. The node keeps the last 1000 events itself, because
  Docker remembers only 256. Commands run in a container are left out: health
  checks make hundreds of them. The list starts again when the agent's helper
  restarts, with what Docker still has. A `kill` shows its signal (`15` is a
  request to stop, `9` ends the program at once) and a `die` its exit code.
- **Disk**: four tiles show the count and size of images, container writable
  layers, volumes and build cache, with shortcuts **Prune dangling** and
  **Prune anonymous**. Start here when a node runs low on disk.

With the CLI:

```sh
forge docker events <node-name> --since-secs 3600   # at most one day
forge docker events <node-name> --event start,die,health_status --container <container-name>
forge docker disk-usage <node-name>
```

## Verify

- After a create or remove, the list refreshes and shows the change.
- After a pull, push or prune, the job in **Observe → Jobs** shows
  `succeeded`, and the **Disk** tab shows the new totals.
- The **Events** tab lists the operation, for example `image pull` or
  `volume destroy`.
- **Observe → Audit log** lists the change as `docker.<operation>`, for
  example `docker.image_pull`.

## Troubleshooting

### Common mistakes

- **Pruning to free space on a shared host.** A prune also removes images
  and networks of tools Forge does not manage. Remove the images you know
  are unused instead.
- **Force-removing an image a running container uses.** The container keeps
  running, but it cannot be recreated until the image is pulled again.
- **Pushing without a registry in Forge.** Pushes go only to registries an
  administrator added with pushes allowed. Tag the image for such a registry.
- **Running a delete from CI.** Removes and prunes need a person at a
  terminal to type the name. In a pipeline they exit `2` with
  `confirmation_needs_terminal`.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Docker Engine is not installed or not reachable** | Docker is missing or its service is stopped | Install **Docker Engine** from the App Store, or start the `docker` service |
| "This Forge server does not offer Docker images, volumes and networks yet" | The server is older than the console | Update Forge |
| An action fails with `403` | You lack the `docker.*.manage` action for it | Ask for **Operator** on the node or its cluster |
| A push fails with `403` | Pushes need `registry.manage` | Ask an **Admin** to push, or to give you that action |
| `push only to a registry added in Forge with pushes allowed …` | No registry for the tag's host, or it does not allow pushes | Add the registry with pushes allowed; see [Add a container registry](/docs/guides/registries/) |
| `registry credentials are not accepted here; add the registry in Forge` | A raw API call sent `registry_auth` | Add the registry in Forge and leave credentials out of the request |
| An action fails with `400` and a protected network or reserved label | The network belongs to Docker or Forge, or a label starts with `forge.` | Use another network or label |
| Removing an image or volume fails with "in use" | A container uses it | Remove the container first, or turn on **Force** |
| Creating an overlay network fails | The node is not a Swarm manager | Create it on a manager; see [Docker Swarm](/docs/guides/docker-swarm/) |
| `cancelled: the text did not match …` | The typed name was different | Run the command again and type the exact name it shows |

## Next steps

- [Containers](/docs/guides/containers/)
- [Add a container registry](/docs/guides/registries/)
- [Docker Swarm](/docs/guides/docker-swarm/)
- [`forge docker` reference](/docs/reference/cli/docker/#images-volumes-and-networks)
- [REST API: Docker images, volumes and networks](/docs/reference/rest-api/#docker-images-volumes-and-networks)
