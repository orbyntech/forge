---
title: Work with projects and environments
description: Find services through their project and environment, create projects and environments, and redeploy, promote, protect or move an environment from the console.
sidebar:
  order: 5
---

This guide shows you how to use **Workloads → Projects**: the project list,
each project's page and each environment's page. From there you create and
change projects and environments, see how their services are doing, and
redeploy or promote a whole environment. For the model behind them, see
[Projects, environments and services](/docs/concepts/projects-environments-services/).

## Before you begin

| Task | Needs |
| --- | --- |
| See projects, environments and services | `view` on each environment (**Viewer** or higher); environments you cannot view are left out |
| Create, edit or delete a project | `workspace.manage` on the workspace or the project (**Admin** or **Platform admin**) |
| Create, rename, move, protect or delete an environment | `workspace.manage` on the project, the environment and the cluster involved (**Admin** or **Platform admin**). Turning **Protected** off also needs an MFA-verified session |
| Redeploy or promote an environment | `deploy` on the environment (**Developer**, **Operator**, **Admin** or **Platform admin**) |

- At least one cluster exists. Every environment lives in one cluster; see
  [Clusters](/docs/guides/clusters/).

## Steps

1. **Open the project list.** Select **Projects** in the sidebar. Each card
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
   Nothing is deployed until you add services.

3. **Open a project.** Click its card. The project page shows four
   figures (**Environments**, **Services**, **Replicas**, **Deploys (7d)**)
   and three tabs:

   | Tab | Shows |
   | --- | --- |
   | **Environments** | One card per environment with its cluster and services, plus **New environment** |
   | **Services** | The project's services in a table, grouped by environment |
   | **Activity** | The project's latest deployments, newest first |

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

   The **Services** tab shows a card per service (or a **Table**), with a
   **Needs attention** list of failed and degraded services and links to
   their **Deployments**. **Deployments** lists the environment's
   deployments. **Settings** holds the rest (step 7).

6. **Promote between environments.** On the target environment, select
   **Promote**, pick **From**, then **Preview changes**. The drawer lists
   each service that would be created, updated or moved, with the fields
   that change. Select **Promote** to apply the plan as one services-file
   job; changed services redeploy as rolling updates. Services that exist
   only in the target stay.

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

## Next steps

- [Services](/docs/guides/services/): create, place and deploy services.
- [Health checks](/docs/guides/health-checks/): configure what the status measures.
- [Clusters](/docs/guides/clusters/): create the clusters environments live in.
