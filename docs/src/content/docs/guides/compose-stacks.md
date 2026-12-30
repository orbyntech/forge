---
title: Deploy a compose stack
description: Upload a docker-compose file, preview where each service runs and what the policy allows, start the services you pick, then update, roll back, expose or take the stack down, from the console or the forge CLI.
sidebar:
  order: 6
---

This guide shows you how to run a Docker Compose file on one or more nodes
with Forge: check where each service runs and what the policy allows, start
the services, and then update, roll back, expose and remove the stack. For how
placement, the policy and port binding work, see
[Compose stacks](/docs/concepts/compose-stacks/). To keep the stack in a file
in your repository and apply it from CI, see
[Deploy a stack from YAML](/docs/guides/deploy-stack-with-yaml/).

## Before you begin

- **Linux nodes with Docker Engine** from the App Store, which includes the
  Compose plugin. Compose stacks do not run on Windows nodes. See
  [Containers](/docs/guides/containers/).
- **An environment that is not on a Docker Swarm cluster.** Swarm clusters
  use [swarm stacks](/docs/guides/docker-swarm/#deploy-a-compose-stack-to-the-swarm).
- **Permissions:**

  | Task | Cedar action | Roles |
  | --- | --- | --- |
  | Create, update, deploy, roll back and take down stacks | `stack.manage` on the environment | **Developer**, **Operator**, **Admin**, **Platform admin** |
  | Run a stack's services on a node | `server.manage` on that node | **Operator**, **Admin**, **Platform admin** |
  | Deploy host-access settings (privileged mode, host network, the Docker socket, binds outside approved folders) | `stack.privileged` on the environment, with an MFA-verified session when MFA is required | **Admin**, **Platform admin** |

  Creating a stack also checks `server.manage` on its node, so a
  **Developer** needs **Operator** on the nodes, or an access profile that
  adds `server.manage` there. See
  [Compose extensions and policy](/docs/reference/compose-extensions/#policy).
- **Bind mounts** outside the stack folder must be inside an
  [approved file root](/docs/guides/approve-file-roots/) on that node.

## Steps

### 1. Open the New stack page

1. Open a node, select the **Docker** tab (**Containers**), then
   **Create** → **Create from Compose**.
2. The **New stack** page opens at `/stacks/new`, with that node and its
   environment already chosen.

The list of all stacks is at `/stacks`. It is not in the sidebar; open the
address, or use the command palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>).

### 2. Choose the node, environment and name

1. Choose the **Node**. Services without their own placement run there.
2. Choose the **Environment**. It decides who may change the stack and where
   its audit entries go.
3. Enter a **Stack name** (`a-z`, `0-9`, `-`, `_`). On the node, Docker
   Compose runs it as the project `forge-<environment>-<stack>`.

### 3. Add the compose file

1. Paste the file into **compose.yaml**, or select **Upload file**.
2. Optional: expand **Environment (.env) — optional** and add variables, or
   select **Upload .env**. Forge stores the `.env` encrypted and never shows
   the values again. Keep passwords here, not in the compose file.
3. Optional: set **Folder (optional)** inside an approved root, instead of
   `/opt/forge/stacks/<environment>/<stack>/`.

To run a service on another node, name the node in the file. Either form
works:

```yaml
services:
  web:
    image: nginx:1.27
    ports: ["8080:80"]
    x-forge: { node: lab-b }
  worker:
    image: ghcr.io/<org>/worker:1.0
    deploy:
      placement:
        constraints: ["node.hostname == lab-c"]
```

![The New stack page with a compose file pasted and the preview column grouped by node](../../../assets/screenshots/compose-stacks-new-stack.webp)

### 4. Check the preview

The preview on the right refreshes a moment after you stop typing; select
**Refresh** to check again. **Preview** in the page header hides or shows the
column, and the console remembers your choice.

The preview groups services by node. For each service it shows the image,
ports, volumes, variables (secret values masked), dependencies, health check
and the policy result:

- ✔ allowed;
- ⚠ needs `stack.privileged`: only an administrator can start it;
- ✘ blocked: change the file. Blocked settings, such as `build:`, are never
  allowed.

Each port shows the address it binds to. Ports bind to the node's cluster
address (or `127.0.0.1`) unless the service lists them in `x-forge.public`.
Read this before you start anything: it is where you catch a port that would
be open to the internet, or a service placed on the wrong node.

### 5. Start the services

1. Under **Services to start**, tick the services to run. Their dependencies
   start too.
2. In the action bar at the bottom of the page, select **Save & Start**. Or
   select **Save** to keep revision 1 without starting anything, for example
   when someone else deploys it.

**Save & Start** stays disabled, with the reason in its tooltip, until the
preview passes.

Forge runs one `stack.action` job per node and follows each job on the page.
Select **Open stack** to go to the stack. Each service appears with its state
and health, and is listed as a service of the environment.

The deploy is done when every service runs and those with a health check are
healthy. A one-off task, such as a database migration, has to end without an
error: the deploy waits for it, and fails with it. If the deploy fails after some containers have started, the stack is
`failed`, and the services that do run are listed with the error, so that alert
rules see them.

What counts as a one-off task, and how long a deploy waits for it:

| The compose service | The deploy waits |
| --- | --- |
| Another service waits for it with `service_completed_successfully` | Until it ended |
| Has `restart: "no"` | Until it ended, at most 9½ minutes. If it still runs then, the deploy succeeds |
| Has `restart: on-failure` | At most 30 seconds, because many services use this policy too |
| Has one of these, and publishes `ports` or passes a health check | Until it runs, as for any service |

A task that fails after the deploy went on raises an alarm if an alert rule
covers it. For a migration that takes longer, have the services that need it
wait with `depends_on` and `service_completed_successfully`.

The deploy appears in the deployments feed with the source **Stack**: on
**Overview** under **Recent deployments**, on the project's **Activity** tab
and on the environment's **Deployments** tab. Select it to open **Deploy of
stack …** and follow each node's job live. See
[Every deploy in one feed](/docs/concepts/deployments/#every-deploy-in-one-feed).

#### Do it with the CLI

```sh
# Check the file and see the placement and policy plan; nothing is saved
forge stacks create shop --environment prod --node lab-b -f compose.yaml --env-file prod.env --dry-run

# Save revision 1
forge stacks create shop --environment prod --node lab-b -f compose.yaml --env-file prod.env --note "first version"

# Deploy it and wait for every node's job (exit 10 if one fails, 8 on timeout)
forge stacks deploy shop --environment prod --wait --yes
```

Without `--wait`, `forge stacks deploy` prints the queued jobs:

```text
JOB                                   KIND          STATUS
01900000-0000-7000-8000-000000000061  stack.action  queued
01900000-0000-7000-8000-000000000062  stack.action  queued
```

With `--wait`, the same table shows each job as `succeeded`. Without
`--yes`, the command asks `Deploy revision 1 of stack "shop" on <server>?`
and waits for you to type `yes`. Add `--services web,worker` to start only
some services, and `--pull` to pull images again.

### 6. Start from a template instead (optional)

Templates give you a working compose file with pinned images, health checks
and named volumes.

1. On **New stack**, choose **From a template**, then Nginx, PostgreSQL,
   Redis, MariaDB, WordPress or Uptime Kuma.
2. Fill in the variables (ports, users). Leave a password empty and Forge
   generates a strong one and stores it encrypted in the stack's `.env`.
3. Select **Save**. A template saves revision 1 only; open the stack and
   select **Deploy** to start it.

With the CLI:

```sh
forge stacks templates
forge stacks from-template postgres db --environment prod --node lab-c --set POSTGRES_USER=app
forge stacks deploy db --environment prod --wait --yes
```

`forge stacks templates` lists the templates with `ID`, `TITLE`, `CATEGORY`
and `DESCRIPTION` columns; `-o json` adds each template's variables. The
`postgres` template takes `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`
and `PORT`; an empty or missing secret such as `POSTGRES_PASSWORD` is
generated.

### 7. Update and roll back

1. Open the stack and select **Update**.
2. Edit the compose file. Leave **.env (blank keeps the stored values)**
   empty to keep the stored variables. Text you enter replaces every stored
   variable.
3. Optional: enter a **Note (optional)**, which shows in the revision list.
4. Select **Save**. A changed compose file or `.env` becomes a new revision.
   Nothing changes on the nodes yet.
5. Select **Deploy** to apply it. Tick **Pull images again** to fetch newer
   images with the same tag.

To roll back, open the **Revisions** tab, compare a revision with the latest,
and select **Roll back to this**.

With the CLI:

```sh
forge stacks update shop --environment prod -f compose.yaml --note "bump nginx"
forge stacks deploy shop --environment prod --wait --yes

forge stacks revisions shop --environment prod
forge stacks rollback shop --environment prod --wait --yes            # the revision before the deployed one
forge stacks rollback shop --environment prod --to 2 --wait --yes     # a given revision
```

```text
$ forge stacks revisions shop --environment prod
REVISION  SHA256     AUTHOR                                     AT                       NOTE
2         <sha256>   user:01900000-0000-7000-8000-000000000003  2026-11-16 10:31:05 UTC  bump nginx
1         <sha256>   user:01900000-0000-7000-8000-000000000003  2026-11-14 09:12:40 UTC  first version
```

`SHA256` is the hash of the revision's compose text, cut to 60 characters in
the table.

A rollback is a deploy of an older revision, so it appears in the
deployments feed too. If someone saved the stack after you read it, the
update exits `7` with `stale_version`; read it again and retry.

### 8. Operate services

On the **Services** tab, each node lists its services. Use **Start** or
**Stop**, **Restart**, **Pull image** and **Logs** per service, or **Pull**
and **Restart all** for the whole node. Select **Refresh state from the
nodes** to read the state again.

With the CLI:

```sh
forge stacks service shop restart --node lab-b --services web --wait
forge stacks logs shop web --node lab-b --tail 100
forge stacks refresh shop --environment prod
```

These start and stop existing containers; they are not deploys and do not
appear in the deployments feed.

### 9. Expose a service through Nginx

1. Open the stack, open **More stack actions** and select **Expose via
   Nginx**.
2. Choose the **Service** and its **Port** (the published host port).
3. Enter the **Domains**, choose **TLS**, and tick the nodes under **Edges
   (nodes running Nginx)**.
4. Select **Create Site**, then **Open Ingress** and apply the site on its
   edges. Nothing changes on the edges until you apply.

Without a [cluster network](/docs/guides/cluster-network/), the service
listens on `127.0.0.1` only, so the edge must be the service's own node with
Nginx installed.

### 10. Deploy automatically (optional)

- **From CI:** the stack's **Webhooks** tab creates a deploy webhook. A
  delivery deploys the stack, and can set the image tag. See
  [Deploy a tag to a stack](/docs/guides/deploy-webhooks/#deploy-a-tag-to-a-stack).
  Webhook deploys appear in the feed with the source **Webhook**.
- **When an image tag moves:** `forge stacks watch` asks the registries every
  few minutes and deploys the stack again (with pull) when a tag points at a
  new digest. These deploys appear with the source **Tag watch**.

  ```sh
  forge stacks watch shop --environment prod --every 15 --window 02:00-04:00 --yes
  forge stacks watch shop --environment prod          # show the watch
  forge stacks watch shop --environment prod --off --yes
  ```

### 11. Take the stack down and delete it

1. Open **More stack actions** and select **Down…**.
2. Tick **Also remove volumes (data is lost)** only if you want to delete the
   stack's named volumes.
3. Confirm with **Down** (or **Down and delete data**). Files in a folder you
   chose stay; Forge's own folder is removed when it is empty.
4. To delete the stack and its revisions, select **Delete…** once it is down
   on every node.

With the CLI:

```sh
forge stacks down shop --environment prod --wait --yes
forge stacks delete shop --environment prod
```

`forge stacks down --volumes` and `forge stacks delete` ask you to type the
stack name at the terminal; `--yes` does not skip it:

```text
Delete stack "shop" and its revisions on https://forge.example.com?
Type `shop` to confirm: shop
```

## Verify

- The stack page shows each service as `running` (and `healthy` when it has
  a health check).
- `forge stacks list --environment prod` shows the stack with
  `REVISION` and `DEPLOYED` equal and `STATUS` `deployed`.
- The deploy shows on **Overview → Recent deployments** with **Stack** as its
  trigger, and `forge deployments list --environment <environment-id>`
  lists it with `SOURCE` `stack`.
- **Observe → Audit log** shows `stack.create`, `stack.update`, `stack.deploy`,
  `stack.service` or `stack.down` with the stack name, revision and nodes.
- On the node: `docker compose ls` lists `forge-<environment>-<stack>`.

## Troubleshooting

### Common mistakes

- **Saving and expecting it to run.** **Save**, a template and
  `forge stacks create` or `update` only store a revision. Deploy it.
- **Publishing a port and expecting the internet to reach it.** Ports bind
  to the internal address unless listed in `x-forge.public`. Expose the
  service through Nginx instead.
- **`depends_on` across nodes.** Compose dependencies only work on one node.
  Place both services on the same node, or use the cluster network and
  retry logic.
- **Putting secrets in `compose.yaml`.** The file is stored and shown in
  revisions. Put secrets in the `.env`, which is sealed.
- **Taking a stack down with `--volumes` by habit.** That deletes the data.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| `no node named …` | `x-forge.node` or a constraint names an unknown host | Use the node's hostname or display name |
| `… depends on …, which runs on another node` | `depends_on` across nodes | Place both services on the same node |
| `needs stack.privileged` | A host-access setting | Ask an administrator to deploy it, or remove the setting |
| `… is outside the stack folder and the approved file roots` | A bind mount elsewhere on the host | Approve the folder as a file root, or use a named volume |
| `… lies inside the read-write bind mount …` | One bind (or `env_file`) is a subfolder of another service's writable bind | Mount separate folders, or make the outer bind read-only (`:ro`) |
| `… contains the stack folder (compose.yaml, .env)` | A read-write bind of `.` | Mount it read-only (`.:/app:ro`) or mount a subfolder such as `./app` |
| `… is a symbolic link; bind sources must be real folders` | A link on the way to a bind source on the node | Replace the link with the real folder |
| `unknown service key …` | A key that is not part of the Compose specification | Remove it, or prefix it with `x-` |
| `the Docker Compose plugin is not installed` | Docker without Compose v2 | Install **Docker Engine** from the App Store |
| The job fails with a `docker compose failed` message | An image pull or a health check failed | Read the message and the service **Logs**, fix and deploy again |
| `no earlier revision is deployed: pass --to <revision>` | `forge stacks rollback` with only revision 1 deployed | Pass `--to <revision>` |
| `deletes need a person at a terminal …` (`confirmation_needs_terminal`) | `delete` or `down --volumes` ran without a terminal | Run it in a terminal, or use the console |
| The site returns 502 | The edge cannot reach the port | Use a cluster network, or expose from the service's own node |

## Next steps

- [Create a container](/docs/guides/create-container/)
- [Deploy a stack from YAML](/docs/guides/deploy-stack-with-yaml/)
- [Compose stacks](/docs/concepts/compose-stacks/)
- [Compose extensions and policy](/docs/reference/compose-extensions/)
- [`forge stacks` reference](/docs/reference/cli/stacks/)
- [REST API: Compose stacks](/docs/reference/rest-api/#compose-stacks)
