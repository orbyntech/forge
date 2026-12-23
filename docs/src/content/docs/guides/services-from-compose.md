---
title: Run services from a Compose file
description: Describe services in a Compose / Swarm format file, then plan, apply, scale and export them with forge services or a service's YAML tab.
sidebar:
  order: 7
---

This guide shows you how to keep your services in a Compose / Swarm format
file and apply it with Forge. Each entry under `services:` becomes a Forge
service, placed on the right nodes and deployed without Docker Swarm. Use it
when you want Forge services (with health checks, ingress and releases) but
like to write them as Compose. To run a Compose file as one unit instead, see
[Deploy a compose stack](/docs/guides/compose-stacks/).

## Before you begin

- **Permissions:**

  | Task | Cedar action | Roles |
  | --- | --- | --- |
  | Plan and apply a file, scale a service | `deploy` on the environment | **Developer**, **Operator**, **Admin**, **Platform admin** |
  | Place a service on a node it does not run on yet | `server.manage` on that node | **Operator**, **Admin**, **Platform admin** |
  | Privileged settings (`cap_add`, `devices`, `sysctls`, host paths outside approved roots) | `stack.privileged`, with an MFA-verified session when MFA is required | **Admin**, **Platform admin** |
  | Mount a credential vault item that the service did not use before | Platform administrator with `secret.read` (MFA when required) | **Platform admin** |

- **An environment** in a cluster with Linux nodes that run Docker Engine.
  Docker Swarm clusters are not supported; use a
  [swarm stack](/docs/guides/docker-swarm/#deploy-a-compose-stack-to-the-swarm)
  there.
- **The `forge` CLI**, signed in, or the console for single services.
- The keys Forge reads are listed in the
  [services file reference](/docs/reference/services-yaml/).

## Steps

### 1. Write the file

Write `compose.yaml` with a top-level `name`:

```yaml
name: shop
services:
  web:
    image: nginx:1.27
    ports: ["8080:80"]
    deploy:
      replicas: 2
```

Why `name` matters: Forge records which file manages each service by this
name. A later apply of the same file updates or removes those services; a
different file cannot take them over. Without `name`, the file is called
`default`.

`deploy.replicas` is the number of nodes the service runs on, one copy per
node. Forge picks eligible nodes: online, not drained, in the environment's
cluster and matching any placement constraints.

`env_file` entries are read by the CLI, relative to the file, and sent as
`environment`; a key under `environment` wins over the same key in an
`env_file`, as in Compose.

### 2. See what would change

```sh
forge services plan -f compose.yaml --environment <environment>
```

The plan changes nothing. It lists one line per service with its action
(`create`, `update`, `move`, `remove` or `unchanged`), the nodes it runs on
afterwards, and what changes:

```text
Environment  prod (file `shop`)
  create     web                      on lab-b, lab-c; adds lab-b, lab-c
```

After a later edit, a changed image and a changed node list look like this
(the field names are the service's spec keys, plus `environment variables`):

```text
Environment  prod (file `shop`)
  update     web                      on lab-b, lab-c; changes image
  move       api                      on lab-c, lab-d; adds lab-d; takes off lab-b
```

A `remove` line means the
file no longer lists a service it applied before; pass `--no-prune` to keep
such services.

### 3. Apply it

```sh
forge services apply -f compose.yaml --environment <environment> --wait
```

The command prints the plan again and asks `Apply this to <environment>?`;
type `yes`, or pass `--yes`. When nothing changes, it prints
`Nothing to do.` and exits `0`.

Forge then starts one `app.action` job per node (deploys on new or changed
nodes, removals on nodes a service leaves). With `--wait`, the CLI waits for
every job and prints them:

```text
JOB                                   KIND        STATUS
01900000-0000-7000-8000-000000000071  app.action  succeeded
01900000-0000-7000-8000-000000000072  app.action  succeeded
```

`--wait-timeout-secs` (default `1800`) limits the wait; exit `10` means a job
failed, `8` that the wait timed out.

:::note
An apply starts deploy jobs directly. Follow them in **Observe → Jobs**;
they are not recorded in the deployments feed. A later **Deploy** of the
service from its page, or `forge services deploy`, is recorded there with
the source **Manual**.
:::

### 4. Change the node count without editing the file

```sh
forge services scale web 3 --environment <environment> --yes
```

`scale` prints the plan for that one service and deploys it on the nodes it
gains. Use it for a quick change; write the new `replicas` into your file
afterwards, or the next apply of the file sets it back.

### 5. Write the current state back to a file

```sh
# One service
forge services export web --environment <environment> > web.yaml

# Every service of the environment
forge services export --environment <environment> > compose.yaml
```

Use this to start a file from services you created in the console, or to
see what Forge stores after a change.

### 6. Edit one service in the console

1. Open the service page (**Workloads → Services**, then the service).
2. Select the **YAML** tab. It shows the service as a services file.
3. Edit the text. Syntax errors are marked on their line as you type.
4. Select **Plan**. Each service shows a badge (`create`, `update`, `move`,
   `remove` or `unchanged`), its nodes, and what it changes, adds or takes
   off. Only real changes are listed: Forge compares the file with the
   service as the same file would store it, so defaults a service made in
   the console leaves out (orchestration, restart policy) do not show up.
5. Select **Apply**. A toast says how many jobs started.

The **YAML** tab never removes other services of the same file: it applies
with pruning off. **Apply** stays disabled until you have planned the
current text.

![The storefront service's YAML tab after Plan: the edited Compose file and an update badge listing the nodes and the changed fields, with Apply enabled](../../../assets/screenshots/services-from-compose-yaml-plan.webp)

### 7. Mount secrets and configs (optional)

Keep secret values out of the file. Store each value as a credential vault
item first: **Admin → Secrets & registries**, **Vault** tab, **Credential**;
the **Password** field holds the value. Then declare it `external: true` at
the top level and list it under the service:

```yaml
services:
  api:
    image: registry.example.com/api:2
    secrets: [db_password]
secrets:
  db_password: { external: true, name: "DB password" }
```

The container reads it at `/run/secrets/db_password`. When you rotate the
item, the service page shows a warning to deploy it again until its next
deploy, because nodes keep the old file until then. See
[Secrets and configs](/docs/reference/services-yaml/#secrets-and-configs).

## Verify

- `forge services plan` on the same file shows every service as
  `unchanged`.
- `forge services list --environment <environment>` shows the services, with
  one running instance per node.
- **Observe → Audit log** shows `services.apply` (or `service.scale`) with the
  changes and the jobs.

## Troubleshooting

### Common mistakes

- **Applying a file without `name`.** It becomes `default` and can prune the
  services of another unnamed file. Always set `name`.
- **Editing the file and scaling by hand.** The next apply resets
  `replicas` to the file's value.
- **Expecting `build:` to work.** Forge runs images; build them in CI and
  reference them by tag.
- **Using `file:` for a secret.** The server never reads files from your
  machine. Use a vault item and `external: true`.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| `services.web.build: Forge runs images …` | The key is not supported | Remove it; the message names each refused key |
| `… 3 nodes wanted, 2 eligible` | Too few nodes match: offline, drained, wrong cluster, constraints or reservations | Lower `replicas`, add nodes or relax the constraints |
| `… is managed by the services file …` (exit `7`) | Another file applied a service of that name | Change it in that file, or rename it |
| `… changed since the plan was made` (exit `7`) | Someone saved the service in between | Run the apply again |
| `secrets.db.file: the server never reads files …` | A secret or config uses `file:` | Store the value in the vault and declare it `external: true` |
| `no credential vault item is named …` | The name does not match a vault item | Fix `name:` or create the item |
| `Apply this to …: confirmation needed; pass --yes in non-interactive use` | No terminal to answer the prompt | Add `--yes` |
| Deploy fails with `… update the agent first` | The node's agent cannot write secret files | Update the agent on that node |
| A removed service stays listed for a while | Its `remove` jobs are still running | It is deleted once its instances are gone |

## Next steps

- [Services](/docs/guides/services/) for single services in the console.
- [Services file reference](/docs/reference/services-yaml/).
- [`forge services` CLI reference](/docs/reference/cli/services/#services-files).
