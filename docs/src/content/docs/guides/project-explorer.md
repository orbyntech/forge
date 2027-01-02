---
title: Work with projects and environments
description: Find services through their project and environment, create projects and environments, and redeploy, promote, protect or move an environment from the console or the forge CLI.
sidebar:
  order: 5
---

This guide shows you how to use **Workloads → Projects**: the project list,
each project's page and each environment's page. From there you create and
change projects and environments, see how their services are doing, and
redeploy or promote a whole environment. Each task also has the matching
`forge projects` and `forge environments` commands. For the model behind
them, see
[Projects, environments and services](/docs/concepts/projects-environments-services/).

A project is one application. Its environments, such as `staging` and
`production`, are the stages it runs in, each in one cluster. Working through
the project keeps every stage of an application side by side, so you can
compare them and copy a tested stage onto the next.

## Before you begin

| Task | Needs |
| --- | --- |
| See projects, environments and services | `view` on each environment (**Viewer** or higher); environments you cannot view are left out |
| Create, edit or delete a project | `workspace.manage` on the workspace or the project (**Admin** or **Platform admin**) |
| Create, rename, move, protect or delete an environment | `workspace.manage` on the project, the environment and the cluster involved (**Admin** or **Platform admin**). Turning **Protected** off also needs an MFA-verified session |
| Redeploy or promote an environment | `deploy` on the environment (**Developer**, **Operator**, **Admin** or **Platform admin**) |

- At least one cluster exists. Every environment lives in one cluster; see
  [Clusters](/docs/guides/clusters/).
- For the CLI: `forge` is installed and signed in. Commands take a project,
  environment or cluster by id or name.

## Steps in the console

1. **Open the project list.** Select **Workloads → Projects** in the sidebar. Each card
   shows a project's colour tile, owner, description, its environments (with
   a lock on protected ones, their service count and an `ok`, `empty` or
   issue badge) and how many services are containers or native.
   **Search projects** filters by name and description. **Nested table**
   switches to one table of every service, grouped by project and
   environment; **Cards** switches back. The page remembers your choice.

   Environments created before projects were required appear on an
   **Unassigned** card. Open one of them and use
   **Settings → Project → Change…** to attach it to a project.

2. **Create a project.** Select **New project**. Fill in the **Name**
   (lower-case letters, digits and dashes), the **Owner team**, the
   **Description** and a **Colour**. Under **Environments**, the form starts
   with `production` (protected) and `staging`; rename them, pick each one's
   cluster, toggle **Protected**, or use **Add environment**. The
   **Summary** shows what will be created. Select **Create project**.
   Nothing is deployed until you add services. Mark production-like stages
   **Protected** now: protection keeps them from being deleted, and turning
   it off later needs an MFA check.

   ![The New project page with a protected production environment and a staging environment, and the Summary panel](../../../assets/screenshots/project-explorer-new-project.webp)

3. **Open a project.** Click its card. The project page shows four
   figures (**Environments**, **Services**, **Replicas**, **Deploys (7d)**)
   and three tabs:

   | Tab | Shows |
   | --- | --- |
   | **Environments** | One card per environment with its cluster and services, plus **New environment** |
   | **Services** | The project's services in a table, grouped by environment |
   | **Activity** | The project's latest deployments, newest first: release rollouts and manual, webhook, stack and tag-watch deploys, each labelled with its source (**Release**, **Manual**, **Webhook**, **Stack** or **Tag watch**) |

   The header has **Edit** (name, owner, description, colour),
   **+ Environment**, **+ Service** (in the first environment) and a delete
   button. You can delete a project only once it has no environments.

4. **Add an environment.** Select **+ Environment** on the project page, or
   **+** in the environment tabs of an environment page. In the
   **New environment** drawer, enter the **Name** (unique within its
   cluster), pick the **Cluster**, and optionally **Copy services from**
   another environment, which starts it with the same service definitions
   as a promote job. Select **Create**.

5. **Open an environment.** Click an environment card. The tabs at the top
   switch between the project's environments. The header names the cluster
   and its mode, and has:

   | Button | Does |
   | --- | --- |
   | **Logs** | Opens **Logs** filtered to every service of the environment |
   | **Redeploy** | Redeploys every service as a rolling update, each as its own job, after you confirm. Services on one node have a short outage while they restart |
   | **Promote** | Copies another environment's service definitions onto this one (see the next step) |
   | **+ Service** | Opens **New service** in this environment |

   The **Services** tab shows a card per service (or a **Table**), with its
   [pods](/docs/guides/services/#pods): a circle for each copy, which you can
   point at for details or select to open. Above the cards is a
   **Needs attention** list of failed and degraded services and links to
   their **Deployments**. **Deployments** lists the environment's
   deployments. **Settings** holds the rest (step 7).

   ![A protected environment page with the Logs, Redeploy and Promote buttons, a Needs attention list, and service cards with a circle for each pod](../../../assets/screenshots/project-explorer-environment.webp)

6. **Promote between environments.** On the target environment, select
   **Promote**, pick **From**, then **Preview changes**. The drawer lists
   each service that would be created, updated or moved, with the fields
   that change. Select **Promote** to apply the plan as one services-file
   job; changed services redeploy as rolling updates. Services that exist
   only in the target stay. Always read the preview: it is the only place
   that shows which services a promote creates or changes before it runs.

7. **Change an environment's settings.** On the **Settings** tab:

   | Setting | Effect |
   | --- | --- |
   | **Name → Rename** | Changes the label only. Services keep their ids and stay where they are |
   | **Target cluster → Move…** | Moves the environment to another cluster. Running instances keep running; nothing is redeployed |
   | **Project → Change…** | Moves the environment to another project, or attaches one that has none |
   | **Protected** | Marks it as production. Turning it off asks for MFA |
   | **Routes → Open Ingress** | Opens **Ingress** on the environment's cluster, where its domains live |
   | **Danger zone → Delete** | Deletes the environment. Enabled only once it has no services |

   Changes are audited as `project.*` and `environment.*`.

:::note
Old links of the form `/projects?sel=project:<id>`, `?sel=env:<id>` and
`?sel=service:<id>` still work: they open the project page
(`/projects/<project-id>`), the environment page
(`/projects/<project-id>/env/<environment-id>`) or the service page.
:::

## Do the same with the CLI

1. **Create the project.** The name follows the same rules as the console:
   lower-case letters, digits and dashes.

   ```sh
   forge projects create shop --description "Web shop" --owner "web team" --project-color teal
   ```

   `--project-color` takes `blue`, `teal`, `green`, `violet`, `indigo`,
   `orange`, `amber` or `red`. (`--color` is the global flag for coloured
   output, not the project's colour.)

2. **Add its environments.** Each one names its project and its cluster:

   ```sh
   forge environments create shop-staging --project shop --cluster <cluster-name>
   forge environments create shop-prod --project shop --cluster <cluster-name> --protected
   ```

3. **Check the result.**

   ```sh
   forge projects list
   forge environments list --project shop
   ```

   ```text
   ID              NAME  ENVIRONMENTS              SERVICES  OWNER     COLOR  DESCRIPTION
   <project-id>    shop  shop-prod, shop-staging   0         web team  teal   Web shop
   ```

   ```text
   ID                NAME          PROJECT       CLUSTER  PROTECTED
   <environment-id>  shop-prod     <project-id>  lab      yes
   <environment-id>  shop-staging  <project-id>  lab      no
   ```

4. **Preview a promote.** `--dry-run` prints the plan and changes nothing,
   the same as **Preview changes**:

   ```sh
   forge environments promote shop-prod --from shop-staging --dry-run
   ```

   ```text
   Environment  shop-prod (file `shop-staging`)
     create     worker                   on lab-b
     update     api                      on lab-b, lab-c; changes image
     unchanged  web                      on lab-c
   ```

5. **Promote.** Without `--dry-run` the CLI prints the plan, asks you to
   type `yes` (`--yes` skips the prompt), then prints the jobs it started:

   ```text
   Promote shop-staging into shop-prod?
   Type `yes` to continue: yes
   job  <job-id>
   ```

   `--prune` also removes the target's file-managed services that the
   source no longer has. Leave it off unless you mean to delete them.

6. **Redeploy every service of an environment.**

   ```sh
   forge environments redeploy shop-prod
   ```

   It prints one `job  <job-id>` line per service, and
   `skipped  <service>: <reason>` for each service it could not redeploy.

7. **Rename, protect or move an environment.**

   ```sh
   forge environments update shop-staging --name shop-uat
   forge environments update shop-prod --protected false   # asks for MFA
   forge environments move shop-uat <other-cluster>
   ```

8. **Follow the project's deployments.** `forge deployments list` reads the
   same feed as the **Activity** tab; `--project` takes the project id:

   ```sh
   forge deployments list --project <project-id> --since 7d
   ```

   The `SOURCE` column says `release`, `manual`, `webhook`, `stack` or
   `tag_watch`.

9. **Delete what you no longer need.** Deletes ask you to type the name;
   `--yes` cannot skip this (see
   [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).
   An environment must be empty, and a project must have no environments:

   ```text
   $ forge environments delete shop-uat
   Delete environment shop-uat on <forge-url>?
   Type `shop-uat` to confirm:
   ```

See [`forge projects`](/docs/reference/cli/projects/) and
[`forge environments`](/docs/reference/cli/tenants-environments/) for every flag.

## Read a service's status

Service cards and table rows show one status:

| Status | Meaning |
| --- | --- |
| `deploying` | A rollout is in progress |
| `failed` | The last rollout failed, or the health checks fail |
| `running` | The health checks of its active nodes pass |
| `degraded` | Some checks fail |
| `stopped` | You stopped it |
| `unknown` | No check result yet |
| `not placed` | It runs on no node yet |

To start, stop or restart a service on one node, or read its log there,
open the service page; see [Services](/docs/guides/services/).

## Verify

- The new project's card on **Projects** lists its environments with their
  service counts.
- The environment page names the cluster you picked.
- After **Redeploy**, **Observe → Jobs** shows one deploy job per service.
- `forge environments list --project <project>` lists the environments with
  the cluster you picked.

## Common mistakes

- **Promoting without a preview.** A promote changes running services. Read
  **Preview changes** or `--dry-run` first.
- **Using `--prune` out of habit.** It deletes services from the target.
- **Leaving production unprotected.** Tick **Protected** (or
  `--protected`) when you create a production environment.
- **Expecting a rename to move services.** **Rename** changes the label
  only; services keep their ids and nodes.
- **Passing a project name to `forge deployments list --project`.** It
  takes the project id; get it from `forge projects list`.
- **Deleting a project that still has environments.** Delete or move the
  environments first.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| An environment is missing | You lack `view` on it | Ask an admin for a role on the environment or its project |
| "There is no cluster yet" on **New project** | No cluster exists | Select **Create a cluster** first |
| **+ Service** is disabled on a project | The project has no environment | Add an environment first |
| **Promote** is disabled | The project has no other environment | Add another environment |
| Deleting a project is refused: "a project can only be deleted when it is empty" | The project still has environments | Delete or move its environments first |
| **Delete** is disabled on an environment | It still has services | Delete or move its services first |
| **Deploy stats unavailable** under **Deploys (7d)** | The server has no deployments feed, or the request failed | Reload. The rest of the page works without it |
| `forge environments delete` fails with exit `7` and names services and stacks | The environment still holds services or stacks | List them with `forge services list --environment <name>` and `forge stacks list --environment <name>`, then delete or move them |
| `confirmation needed; pass --yes in non-interactive use` | `promote`, `redeploy`, `move` or `projects update` ran without a terminal | Pass `--yes` in scripts |
| `confirmation_needs_terminal` on a delete | Deletes need a person at a terminal | Run it in a terminal, or delete in the console |

## Next steps

- [Services](/docs/guides/services/): create, place and deploy services.
- [Deployments](/docs/concepts/deployments/): what the deployments feed records.
- [Health checks](/docs/guides/health-checks/): configure what the status measures.
- [Clusters](/docs/guides/clusters/): create the clusters environments live in.
