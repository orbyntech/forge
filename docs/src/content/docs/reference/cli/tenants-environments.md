---
title: forge tenants and forge environments
description: List and create tenants, and list, create, change, promote, redeploy, delete and move environments between clusters.
sidebar:
  order: 17
---

`forge tenants` and `forge environments` manage the workspace's tenancy:
tenants, and the environments that hold your services inside a cluster.
For the model, see [Clusters and nodes](/docs/concepts/clusters/); for the tasks,
see [Working inside a cluster](/docs/guides/clusters/). Roles can be bound on a
tenant or an environment; see [Roles and access](/docs/guides/roles-and-access/).
Every command takes the [global flags](/docs/reference/cli/#global-flags).

## Commands

| Command | What it does |
| --- | --- |
| [`forge tenants list`](#forge-tenants-list) | Lists the tenants of the workspace |
| [`forge tenants create`](#forge-tenants-create) | Creates a tenant |
| [`forge environments list`](#forge-environments-list) | Lists the environments you can see |
| [`forge environments create`](#forge-environments-create) | Creates an environment in a cluster |
| [`forge environments move`](#forge-environments-move) | Moves an environment, with its services, to another cluster |
| [`forge environments update`](#forge-environments-update) | Renames an environment, or changes its protection |
| [`forge environments promote`](#forge-environments-promote) | Makes an environment's services match another environment's |
| [`forge environments redeploy`](#forge-environments-redeploy) | Deploys every service of an environment again |
| [`forge environments delete`](#forge-environments-delete) | Deletes an empty environment |

The CLI cannot rename or delete tenants.

### forge tenants list

Lists the tenants of the workspace. Needs `view` on the workspace.

**Synopsis**

```text
forge tenants list [OPTIONS]
```

**Arguments and flags**

This command takes no arguments.

**Examples**

```sh
# Every tenant
forge tenants list
# Tenant ids, for role bindings
forge -o json tenants list | jq -r '.result[] | "\(.id) \(.name)"'
```

**Output**

```text
$ forge tenants list
ID  NAME  CREATED
```

```json
$ forge -o json tenants list
{
  "result": [],
  "schema": "forge.cli/v1"
}
```

The capture comes from a system without tenants. Each element of `result` has
the shape shown under [`forge tenants create`](#forge-tenants-create).

Exit codes: `0` success; `3` not signed in; `4` permission denied; `9` server
unreachable.

**See also**: [`forge tenants create`](#forge-tenants-create),
[`forge access grant`](/docs/reference/cli/access/#forge-access-grant).

### forge tenants create

Creates a tenant. Needs `workspace.manage` on the workspace (**Admin** or
**Platform admin**). Audited as `tenant.create`.

**Synopsis**

```text
forge tenants create [OPTIONS] <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<name>` | string | — | yes | The tenant's name, 1 to 100 characters. Spaces around it are trimmed | `acme` |

**Examples**

```sh
# Create a tenant
forge tenants create acme
# Create a tenant and bind a role on it
TENANT_ID=$(forge -o json tenants create acme | jq -r '.result.id')
forge access grant <user> operator "tenant:$TENANT_ID"
```

**Output**

The table output prints the new tenant as a key/value list. With `-o json`:

```json
{
  "schema": "forge.cli/v1",
  "result": {
    "id": "<tenant-id>",
    "workspace_id": "<workspace-id>",
    "name": "acme",
    "created_at": 1794554342323
  }
}
```

Shape from the server's schema; not captured on a live system.

Exit codes: `0` created; `2` the name is empty or longer than 100
characters; `3` not signed in; `4` permission denied; `9` server
unreachable.

**See also**: [`forge tenants list`](#forge-tenants-list),
[Roles and access](/docs/guides/roles-and-access/).

### forge environments list

Lists the environments of the workspace that you can see. Environments you
cannot view are left out.

**Synopsis**

```text
forge environments list [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--limit <N>` | integer | `50` | no | Rows per page. `0` prints every row | `--limit 100` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print. The footer under the table says which page comes next | `--page 2` |
| `--all` | flag | off | no | Every row on one page (same as `--limit 0`). Cannot be combined with `--page` | `--all` |
| `--cluster <CLUSTER>` | cluster id, name or abbreviation | none | no | Only environments in this cluster | `--cluster lab` |
| `--project <PROJECT>` | project id or name | none | no | Only environments of this project | `--project shop` |

**Examples**

```sh
# Every environment you can see
forge environments list
# Environments of one cluster
forge environments list --cluster lab
# Names of one project's environments
forge -o json environments list --project shop | jq -r '.result[].name'
```

**Output**

```text
$ forge environments list
ID                                    NAME  PROJECT                               CLUSTER  PROTECTED
01900000-0000-7000-8000-000000000018  test  01900000-0000-7000-8000-000000000060  lab      false
```

```json
$ forge -o json environments list
{
  "result": [
    {
      "cluster": "lab",
      "cluster_id": "01900000-0000-7000-8000-000000000005",
      "created_at": 1794554498041,
      "id": "01900000-0000-7000-8000-000000000018",
      "name": "test",
      "project_id": "01900000-0000-7000-8000-000000000060",
      "protected": false,
      "workspace_id": "01900000-0000-7000-8000-000000000001"
    }
  ],
  "schema": "forge.cli/v1"
}
```

`PROJECT` is the project's id. `CLUSTER` is the cluster's name, from one
call to the cluster list; it falls back to the id when you cannot see the
cluster. In the JSON output the CLI adds that name as `cluster`, next to the
API's `cluster_id`. `project_id` is the project the environment belongs to.

Exit codes: `0` success; `3` not signed in; `9` server unreachable.

**See also**: [`forge environments create`](#forge-environments-create),
[`forge clusters list`](/docs/reference/cli/clusters/#forge-clusters-list).

### forge environments create

Creates an environment of a project in a cluster. Names
are unique within a cluster, so another cluster can have an environment with the
same name. Needs `workspace.manage` on the target cluster and on the
project (**Admin** or **Platform admin**). Audited as `environment.create`.
Create the project first with
[`forge projects create`](/docs/reference/cli/projects/#forge-projects-create),
or in the console under **Projects**.

**Synopsis**

```text
forge environments create [OPTIONS] --cluster <CLUSTER> --project <PROJECT> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<name>` | string | — | yes | The environment's name: free text, 1 to 100 characters, such as `test`, `staging` or `prod`. Spaces around it are trimmed | `staging` |
| `--cluster <CLUSTER>` | cluster id, name or abbreviation | — | yes | The cluster the environment lives in | `--cluster lab` |
| `--project <PROJECT>` | project id or name | — | yes | The project this environment belongs to | `--project shop` |
| `--protected` | flag | off | no | Protect the environment from deletion | `--protected` |

**Examples**

```sh
# Create the test environment of the project shop in the cluster lab
forge environments create test --cluster lab --project shop
# Create a protected production environment
forge environments create prod --cluster edge-eu --project shop --protected
```

**Output**

The table output prints the new environment as a key/value list. With `-o json`,
`result` has the shape of one element of
[`forge environments list`](#forge-environments-list).

Shape from the server's schema; not captured on a live system.

Exit codes: `0` created; `2` an invalid name, an ambiguous cluster or
project name, or a cluster or project of another workspace; `3` not
signed in; `4` permission denied; `6` no such cluster or project; `7` the
cluster already has an environment with that name; `9` server unreachable.

**See also**: [`forge environments move`](#forge-environments-move),
[`forge projects create`](/docs/reference/cli/projects/#forge-projects-create),
[`forge services create`](/docs/reference/cli/services/#forge-services-create),
[`forge stacks create`](/docs/reference/cli/stacks/#forge-stacks-create),
[Create an environment](/docs/guides/clusters/#create-an-environment).

### forge environments move

Moves an environment, with its services, to another cluster. An environment
always stays in a cluster. Needs `workspace.manage` on the environment and on
the target cluster. Audited as `environment.move`.

**Synopsis**

```text
forge environments move [OPTIONS] <ENVIRONMENT> <CLUSTER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<environment>` | environment id or name | — | yes | The environment to move. A name is matched without regard to case; when several clusters have an environment with that name, use the id | `staging` |
| `<cluster>` | cluster id, name or abbreviation | — | yes | The target cluster | `edge-eu` |
| `--yes` | flag | off | no | Skip the confirmation prompt | `--yes` |

:::note
A role on a cluster covers the cluster's nodes, not the environments in it.
Moving an environment does not change who can deploy to it. See
[Authorization](/docs/concepts/authorization/#cluster-scope-and-environment-scope).
:::

**Examples**

```sh
# Move an environment, with a confirmation prompt
forge environments move staging edge-eu
# Move by id without prompting
forge environments move <environment-id> <cluster-id> --yes
```

**Output**

The table output prints the moved environment as a key/value list. With
`-o json`, `result` has the shape of one element of
[`forge environments list`](#forge-environments-list), with the new `cluster_id`.

Shape from the server's schema; not captured on a live system.

Exit codes: `0` moved; `1` you did not confirm; `2` an ambiguous environment or
cluster name, a cluster of another workspace, or no `--yes` where no prompt
is possible; `3` not signed in; `4` permission denied; `6` no such environment
or cluster; `7` the target cluster already has an environment with that name;
`9` server unreachable.

**See also**: [`forge clusters delete`](/docs/reference/cli/clusters/#forge-clusters-delete),
[Move an environment to another cluster](/docs/guides/clusters/#move-an-environment-to-another-cluster).

### forge environments update

Changes an environment's name or its protection. Only
the flags you pass change; pass at least one. Uses
`PATCH /api/v1/environments/{id}`. Needs `workspace.manage` on the
environment. Turning protection off also needs an MFA-verified session: run
[`forge auth step-up`](/docs/reference/cli/auth/#forge-auth-step-up) first.
Audited as `environment.update`.

**Synopsis**

```text
forge environments update [OPTIONS] <ENVIRONMENT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<environment>` | environment id or name | — | yes | The environment to change. A name is matched without regard to case; when several clusters have an environment with that name, use the id | `staging` |
| `--name <NAME>` | string, 1 to 100 characters | unchanged | no | New name, unique in the environment's cluster | `--name preprod` |
| `--protected <BOOL>` | `true` or `false` | unchanged | no | Protect the environment from deletion, or lift the protection. The value is required: a bare `--protected` is a usage error | `--protected true` |

**Examples**

```sh
# Rename an environment
forge environments update staging --name preprod

# Protect production
forge environments update prod --protected true

# Lift the protection (needs a step-up first)
forge auth step-up && forge environments update prod --protected false
```

**Output**

```text
$ forge environments update staging --name preprod
cluster_id   01900000-0000-7000-8000-000000000005
created_at   2026-11-12 09:41:38
id           01900000-0000-7000-8000-000000000018
name         preprod
project_id   01900000-0000-7000-8000-000000000060
protected    false
workspace_id 01900000-0000-7000-8000-000000000001
```

With `-o json`, `result` has the shape of one element of
[`forge environments list`](#forge-environments-list).

Shape from the API types; not captured on a live system.

Exit codes: `0` changed; `2` no flag given, an invalid name or an ambiguous
environment name; `3` not signed in; `4` permission denied or step-up
needed; `6` no such environment; `7` the cluster already has an environment
with that name; `9` server unreachable.

**See also**: [`forge environments list`](#forge-environments-list),
[`forge auth step-up`](/docs/reference/cli/auth/#forge-auth-step-up).

### forge environments promote

Makes an environment's services match another environment's: the same
services file, applied to the target. Uses
`POST /api/v1/environments/{id}/promote`. The CLI always asks for the plan
first (`dry_run: true`) and prints it. With `--dry-run` it stops there.
Otherwise it asks before it applies the plan, unless you pass `--yes`, and
prints the jobs the apply started. A plan with no changes prints
`Nothing to do.` and applies nothing. Needs `view` on the source environment
and `deploy` on the target. Audited as `environment.promote`.

**Synopsis**

```text
forge environments promote [OPTIONS] --from <FROM> <ENVIRONMENT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<environment>` | environment id or name | — | yes | The target: the environment whose services change | `prod` |
| `--from <FROM>` | environment id or name | — | yes | The source environment whose services are copied | `--from staging` |
| `--dry-run` | flag | off | no | Print the plan only. Nothing is written and no job starts | `--dry-run` |
| `--prune` | flag | off | no | Also remove the target's file-managed services that the source no longer has. Services you created by hand are never removed | `--prune` |
| `--yes` | flag | off | no | Apply without asking. Required with `--non-interactive` | `--yes` |

**Examples**

```sh
# See what promoting staging into prod would change
forge environments promote prod --from staging --dry-run

# Promote, removing services staging no longer has, without a prompt
forge environments promote prod --from staging --prune --yes

# Job ids of a promotion, for a CI step
forge -o json environments promote prod --from staging --yes | jq -r '.result.job_ids[]'
```

**Output**

```text
$ forge environments promote prod --from staging
Environment  prod (file `staging`)
  create     worker                   on lab-b
  update     api                      on lab-b, lab-c; changes image
  unchanged  web                      on lab-c
Promote staging into prod?
Type `yes` to continue: yes
job  01900000-0000-7000-8000-0000000000a1
job  01900000-0000-7000-8000-0000000000a2
```

```json
$ forge -o json environments promote prod --from staging --yes
{
  "result": {
    "job_id": "01900000-0000-7000-8000-0000000000a1",
    "job_ids": [
      "01900000-0000-7000-8000-0000000000a1",
      "01900000-0000-7000-8000-0000000000a2"
    ],
    "plan": {
      "changes": [
        { "action": "create", "service": "worker", "nodes": ["lab-b"] },
        { "action": "update", "service": "api", "nodes": ["lab-b", "lab-c"], "fields": ["image"] },
        { "action": "unchanged", "service": "web", "nodes": ["lab-c"] }
      ],
      "environment": "prod",
      "source": "staging"
    }
  },
  "schema": "forge.cli/v1"
}
```

The plan lines have the format of
[`forge services apply`](/docs/reference/cli/services/#forge-services-apply). With `-o json` the CLI prints one document: the plan answer for `--dry-run` or an empty plan, otherwise the apply answer, which carries the plan too.
`job_id` is the first job, kept for older scripts; `job_ids` lists every job.
Shape from the API types; not captured on a live system.

Exit codes: `0` applied, or a dry run or empty plan; `1` you did not confirm;
`2` no `--yes` where no prompt is possible, or an ambiguous name; `3` not
signed in; `4` permission denied; `6` no such environment; `9` server
unreachable.

**See also**: [`forge services apply`](/docs/reference/cli/services/#forge-services-apply),
[`forge services export`](/docs/reference/cli/services/#forge-services-export),
[`forge jobs wait`](/docs/reference/cli/jobs/#forge-jobs-wait).

### forge environments redeploy

Deploys every service of an environment again with its current spec. Uses
`POST /api/v1/environments/{id}/redeploy`. Asks first unless you pass
`--yes`. Services that cannot be deployed are listed as skipped, with the
reason: not placed on a node yet, adopted units that Forge does not deploy,
or refused by a check. Needs `deploy` on the environment. Audited as
`environment.redeploy`.

**Synopsis**

```text
forge environments redeploy [OPTIONS] <ENVIRONMENT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<environment>` | environment id or name | — | yes | The environment to redeploy | `staging` |
| `--yes` | flag | off | no | Redeploy without asking. Required with `--non-interactive` | `--yes` |

**Examples**

```sh
# Redeploy staging, with a prompt
forge environments redeploy staging

# Redeploy and wait for every job
forge -o json environments redeploy staging --yes | jq -r '.result.job_ids[]' | xargs -n1 forge jobs wait
```

**Output**

```text
$ forge environments redeploy staging --yes
job  01900000-0000-7000-8000-0000000000b1
job  01900000-0000-7000-8000-0000000000b2
skipped  legacy-cron: adopted unit
```

```json
$ forge -o json environments redeploy staging --yes
{
  "result": {
    "job_ids": [
      "01900000-0000-7000-8000-0000000000b1",
      "01900000-0000-7000-8000-0000000000b2"
    ],
    "skipped": [
      { "reason": "adopted unit", "service": "legacy-cron" }
    ]
  },
  "schema": "forge.cli/v1"
}
```

Shape from the API types; not captured on a live system. The skipped lines
go to standard output with the job lines.

Exit codes: `0` the jobs started (skipped services do not change it); `1`
you did not confirm; `2` no `--yes` where no prompt is possible, or an
ambiguous name; `3` not signed in; `4` permission denied; `6` no such
environment; `9` server unreachable.

**See also**: [`forge deploy redeploy`](/docs/reference/cli/deploy/#forge-deploy-redeploy),
[`forge jobs wait`](/docs/reference/cli/jobs/#forge-jobs-wait).

### forge environments delete

Deletes an empty environment. Uses `DELETE /api/v1/environments/{id}`. The
server refuses while the environment is protected, while services or stacks
are still in it, or while it owns an object store; deal with those first. Nodes and clusters
that carry the environment as a label lose the label. Needs
`workspace.manage` on the environment. Audited as `environment.delete`.

Before it runs, it asks you to type the environment's name; this command has
no `--yes` (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge environments delete <ENVIRONMENT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<environment>` | environment id or name | — | yes | The environment to delete. When several clusters have an environment with that name, use the id | `staging` |

**Examples**

```sh
# Check that the environment is empty
forge services list --environment staging
forge stacks list --environment staging
# Delete it; type `staging` when asked
forge environments delete staging
```

**Output**

```text
$ forge environments delete staging
Delete environment staging on https://forge.example.com?
Type `staging` to confirm: staging
deleted  01900000-0000-7000-8000-0000000000a4
name     staging
```

```json
{
  "result": {
    "deleted": "01900000-0000-7000-8000-0000000000a4",
    "name": "staging"
  },
  "schema": "forge.cli/v1"
}
```

`deleted` is the id of the environment that was removed. Shape from the CLI
source; not captured on a live system.

When the environment is not empty, the server's message counts what is left
and the CLI adds the commands that list it:

```text
error: remove this environment's 2 service(s) and 1 stack(s) first; see them with `forge services list --environment staging` and `forge stacks list --environment staging` [conflict]
```

Exit codes: `0` deleted; `1` the text you typed did not match
(`cancelled`); `2` an ambiguous name, or no terminal to confirm on
(`confirmation_needs_terminal`); `3` not signed in; `4` permission denied;
`6` no such environment; `7` the environment still has services or stacks,
or owns an object store; `9` server unreachable.

**See also**: [`forge projects delete`](/docs/reference/cli/projects/#forge-projects-delete),
[`forge services delete`](/docs/reference/cli/services/#forge-services-delete),
[`forge stacks delete`](/docs/reference/cli/stacks/#forge-stacks-delete).
