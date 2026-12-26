---
title: Create a container
description: Run a single container on a node from a form, with ports, variables, volumes and limits, under the same policy as compose stacks.
sidebar:
  order: 7
---

This guide shows you how to run one container from an image without writing
a compose file. Forge turns the form into a one-service
[compose stack](/docs/concepts/compose-stacks/) of kind `container`, so you
update, roll back, expose and take it down the same way as any stack.

## Before you begin

- **A Linux node with Docker Engine** from the App Store. Windows nodes are
  not supported.
- **Permissions:**
  - `stack.manage` on the environment (**Developer**, **Operator**,
    **Admin**, **Platform admin**), to save the stack;
  - `server.manage` on the node (**Operator** or higher), to start it there.
- **Host access needs more.** Settings that give the container access to the
  host, such as **Network** `host`, need `stack.privileged` (**Admin** or
  **Platform admin**), with an MFA-verified session when MFA is required.
- **Host folders** you mount must be inside the stack folder or an
  [approved file root](/docs/guides/approve-file-roots/) on the node. A
  volume name (such as `data`) needs no approval.

## Steps

### 1. Open the form

1. Open the node, select the **Docker** tab (**Containers**), then
   **Create** → **Create container**. You can also start from the stack list
   at `/stacks` → **Create container**.
2. The **New container** page opens with the node (and, from the stack list,
   the environment) already chosen.

The form has the sections **Basics**, **Networking**, **Configuration**,
**Resources & health** and a collapsed **Advanced**. On a wide window, the
**Summary** column on the right shows the resulting stack name, node,
environment, image, ports and folder as you type, so you can check the result
before you save.

![The New container page with the Basics and Networking sections filled in and the Summary column on the right](../../../assets/screenshots/create-container-new-container.webp)

### 2. Fill in Basics

1. Choose the **Node** the container runs on.
2. Choose the **Environment** that owns the stack. Access to the stack follows
   the environment, and so do its audit entries.
3. Enter the **Name**. It is also the stack name, lower-cased, so pick one
   that is unique in the environment.
4. Enter the **Image**, such as `nginx:1.27` or `ghcr.io/<org>/app:<tag>`.
   **Choose version** lists the image's tags, newest first.
   Pin a tag rather than `latest`, so a later restart runs the same code.
   Private images need a [registry added in Forge](/docs/guides/registries/).

### 3. Publish ports

1. Under **Networking**, select **Add port** for each container port.
2. Enter the container port. Leave the host port blank to use the same
   number.
3. Choose `tcp` or `udp`.
4. Choose **internal** or **public**:
   - **internal** (the default) binds to the node's cluster address, or to
     loopback when the node has none. Other nodes and an ingress edge can
     reach it; the internet cannot.
   - **public** listens on every interface of the node.

Optional: set **Expose via Nginx** to `http` or `https`. It marks the first
TCP port for a site that you create later from the stack page. Set **Network**
to join a Docker network other than the stack's default.

### 4. Add variables and volumes

1. Under **Configuration**, select **Add environment variable** for each
   variable. Forge stores the values sealed in the stack's `.env` and
   references them as `${KEY}` in the compose file, so they never appear in
   the file or in the console again.
2. Select **Add volume** for each mount. Enter a volume name (data that
   survives the container) or a host path, then the path in the container.
   Tick **read-only** when the container only reads it.
3. Optional: set **Command (optional)** and **Entrypoint (optional)**. Blank
   keeps the image's defaults.

### 5. Set limits and a health check (optional)

Under **Resources & health**:

- **Restart**: `unless-stopped` (the default), `always`, `on-failure` or `no`.
- **CPUs** and **Memory (MiB)**: blank means no limit. Set them on shared
  nodes, so one container cannot starve the others.
- **Health check (optional)**: a command such as
  `curl -fsS http://localhost/ || exit 1`, and its **Interval**. Forge and
  Docker then report the container as healthy or unhealthy instead of only
  running.

### 6. Add labels or a folder (optional)

Open **Advanced** to add **Labels** or set a **Folder (optional)**. The
default folder is `/opt/forge/stacks/<environment>/<name>`.

### 7. Create and start it

1. In the bar at the bottom of the page, leave **Start now** ticked. Untick
   it to save the stack without deploying it.
2. Select **Create and start** (or **Create**).

While a required field is missing, the bar and the **Summary** list what is
still needed.

Forge shows the compose file it generated and follows the deploy job on the
node. Select **Open stack** to manage it.

The start is a stack deploy, so it appears in the deployments feed with the
source **Stack**: on **Overview** under **Recent deployments**, and on the
environment's **Deployments** tab. Select the row to follow the job live, one
tab per node. See [Every deploy in one feed](/docs/concepts/deployments/#every-deploy-in-one-feed).

![The result after Create and start: the generated compose file and the node's succeeded job with its output](../../../assets/screenshots/create-container-result.webp)

### Create the same container from the CLI

The CLI has no form, but it can send the same request to
`POST /api/v1/stacks/containers` with
[`forge api request`](/docs/reference/cli/api/#forge-api-request). Write the
body to a file:

```json
{
  "environment_id": "<environment-id>",
  "server_id": "<node-id>",
  "start": true,
  "container": {
    "name": "web",
    "image": "nginx:1.27",
    "ports": [{ "container": 80, "host": 8080, "protocol": "tcp", "public": false }],
    "env": [{ "key": "APP_MODE", "value": "production" }],
    "volumes": [],
    "restart": "unless-stopped",
    "memory_mb": 256
  }
}
```

```sh
forge api request POST /api/v1/stacks/containers --body @container.json --yes
```

The answer holds the `stack`, the policy `preview` and the deploy `jobs`.
Never put real secrets in a file you commit; pass them through your secret
store and write the file at run time.

## Verify

- The container appears in the node's **Docker → Containers** tab under the
  stack, and in the stack list (`/stacks`) with kind `container`.
- `forge stacks list --node <node-name>` shows it:

  ```text
  ID                                    NAME  KIND       REVISION  DEPLOYED  NODES  STATUS
  01900000-0000-7000-8000-000000000051  web   container  1         1         1      deployed
  ```

- **Observe → Audit log** shows `stack.create` and `stack.deploy`.
- `forge deployments list --environment <environment-id>` lists the deploy
  with `SOURCE` `stack` and `TARGET` `stack web`.

## Troubleshooting

### Common mistakes

- **Expecting a port to be reachable from your desk.** Ports are internal by
  default. Mark the port **public**, or expose it through Nginx.
- **Mounting a host folder outside approved roots.** Use a volume name, or
  ask an administrator to [approve the folder](/docs/guides/approve-file-roots/).
- **Using `latest`.** A redeploy can pull a different image. Pin a tag, or
  pin a digest.
- **Putting a secret in Command.** The command is stored in the compose file.
  Pass secrets as environment variables, which Forge seals.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| `enter an image such as nginx:1.27` | Empty image, or spaces in it | Enter one image reference |
| `a stack named … exists` | The name is taken in the environment | Choose another name |
| `… is outside the stack folder and the approved file roots` | A host path outside approved roots | Approve the folder, or use a volume name |
| `needs stack.privileged` after choosing **Network** `host` | The host network gives the container the node's network | Ask an administrator to start it (with MFA when required), or choose another network |
| The deploy job fails with `pull access denied` | A private image and no registry in Forge for its host | [Add the registry](/docs/guides/registries/), then deploy the stack again |

## Next steps

- [Deploy a compose stack](/docs/guides/compose-stacks/): update, roll back,
  expose and take down.
- [Containers](/docs/guides/containers/)
- [Approve file roots](/docs/guides/approve-file-roots/)
