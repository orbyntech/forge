---
title: Roles and access
description: Create tenants, projects, environments and users, and grant built-in roles scoped to the platform, a workspace, a tenant, a cluster, a project or an environment.
sidebar:
  order: 1
---

This guide shows how to organise the registry, create user accounts and
grant each person a built-in role on exactly the part of the fleet they
need, in the console and with the [`forge` CLI](/docs/reference/cli/). For
custom sets of actions, groups and service accounts, see
[Access profiles](/docs/guides/access-profiles/). For how scopes and
inheritance work, read [Authorization](/docs/concepts/authorization/) first.

## Before you begin

| Task | Cedar action and scope | Who has it |
| --- | --- | --- |
| Create tenants, projects and environments | `workspace.manage` (for an environment: on the target cluster and on the project) | **Platform admin**, **Admin** |
| Create, disable, enable and delete user accounts | `user.manage` on the platform | **Platform admin** only |
| Grant and revoke roles | `user.manage` on the binding's scope | **Platform admin**, or **Admin** inside their workspace |

- Creating users, deleting users and granting roles also need an
  MFA-verified session when the server requires MFA: Forge asks you to step
  up with your code or passkey. Revoking a role does not, so removing
  access is never held up. With MFA not required (the default,
  `[security] require_mfa = false`), every session and API key counts as
  verified. See [Require MFA](/docs/guides/production-setup/#2-require-mfa-for-guarded-actions).
- For the CLI, add a context and sign in first:
  `forge auth login`. See [Sign in](/docs/reference/cli/#sign-in).

The built-in roles, as the console names them:

| Console name | Role id (CLI and API) | In short |
| --- | --- | --- |
| **Platform admin** | `platform_admin` | Everything, including plugins and other workspaces. Only on `platform:root` |
| **Admin** | `workspace_admin` | Manage clusters, projects, environments, nodes, members and secrets |
| **Operator** | `operator` | Add and run nodes: packages, containers, ingress, terminals, jobs |
| **Developer** | `developer` | View, deploy, run jobs and invoke plugins |
| **DBA** | `dba` | Database administration and jobs |
| **Auditor** | `auditor` | Read-only, including the audit log |
| **Viewer** | `customer` (`viewer` accepted on input) | Read-only |

The [Cedar schema](/docs/reference/cedar-schema/#actions) lists every
action each role holds.

## Steps

### 1. Optional: create a tenant

A tenant groups work for one customer or business unit. Skip this step if
you do not need one.

```sh
forge tenants create "Customer A"
forge tenants list
```

```text
ID           NAME        CREATED
<tenant-id>  Customer A  <date>
```

The console has no tenant form; use the CLI or `POST /api/v1/tenants`.

### 2. Create a project and its environments

A role on a project covers all its environments, so create the structure
before you grant roles on it.

In the console, open **Projects** and select **New project**. Enter the
**Name**, optionally an **Owner team** and a **Description**. Under the
environments list, give each environment a name and a cluster, and turn on
**Protected** for production. Select **Create project**.

With the CLI:

```sh
forge projects create shop --description "Web shop"
forge environments create prod --project shop --cluster <cluster-name> --protected
forge environments create staging --project shop --cluster <cluster-name>
```

Project names are 1 to 63 lower-case letters, digits and dashes, unique in
the workspace. Environment names are unique within a cluster; the same
name can exist in another cluster. **Protected** asks for MFA before the
protection is turned off. Each command prints the new item with its `id`;
you need the ids for scopes. `forge environments list --project shop`
shows them later. The requests are audited as `project.create` and
`environment.create`.

### 3. Create a user

There are no email invitations: you create the account with an initial
password and share it with the person over a secure channel.

In the console, open **Admin → Team & access** and select **Add user**.
Enter a **Username**, an **Email** or both, a **Name** and an **Initial
password** of at least 12 characters, then select **Create user**. The
**Grant role** drawer opens next for the new account, which saves a step.

With the CLI, pipe the password on stdin. It is never taken from a flag, so
it stays out of your shell history and the process list:

```sh
read -rs PW && printf '%s\n' "$PW" | forge users create dana --email dana@example.com \
  --display-name "Dana" --password-stdin; unset PW
```

The user signs in with either the username or the email. People who sign
in through [SSO](/docs/guides/sso-oidc/) are matched by verified email
instead, so creating them by email first links their SSO sign-in to this
account.

### 4. Grant a role

1. Choose the scope. A role applies on the scope and everything below it:

   | Scope | Format | Covers |
   | --- | --- | --- |
   | Platform | `platform:root` | Everything. The only scope for **Platform admin** |
   | Workspace | `workspace:<id>` | Everything in the workspace |
   | Tenant | `tenant:<id>` | The tenant |
   | Cluster | `cluster:<id>` | The cluster and its nodes, not the environments placed in it |
   | Project | `project:<id>` | All of the project's environments and their services |
   | Environment | `environment:<id>` | One environment, its services and jobs |

   :::caution
   A role on a cluster covers the cluster's nodes, not the environments
   placed in it or their services. To let someone deploy into an
   environment, bind the role on the environment, the project or the
   workspace.
   :::

2. Grant it. In the console, on **Team & access**, select **Grant role**
   (or **Grant role** in a member's row menu). Enter the **Username or
   email**, pick the **Role** and the **Scope**, then select **Grant**. The
   drawer says it applies immediately, including to running jobs.

   With the CLI (as a platform admin; see the note below for **Admin**):

   ```sh
   forge access grant dana operator environment:<environment-id>
   ```

   The CLI asks first:

   ```text
   Give dana the role operator on environment:<environment-id> at https://<forge-host>?
   Type `yes` to continue:
   ```

   Type `yes`, or pass `--yes` in scripts. A cluster scope can be given by
   name (`cluster:<cluster-name>`); the CLI turns it into the id. The role
   `viewer` is sent as `customer`.

:::note
`forge access grant` looks the person up in the user list, which only a
platform admin can read. As an **Admin**, grant from the console, or send
the username directly:

```sh
echo '{"email": "dana", "role": "operator", "scope": "environment:<environment-id>"}' \
  | forge api request POST /api/v1/role-bindings --body @- --yes
```

`email` accepts a username too.
:::

### 5. Revoke a role when it is no longer needed

In the console, on the **Members** tab, open the member's row menu, select
**Revoke** *role · scope* and confirm with **Revoke**. The confirmation
warns that a group or an Access role may still grant the same.

With the CLI, find the binding id, then revoke it. You must retype the id;
`--yes` cannot skip this:

```sh
forge access list
forge access revoke <binding-id>
```

```text
ID            USER       ROLE      KIND         SCOPE
<binding-id>  <user-id>  operator  environment  <environment-id>
```

```text
Remove role binding <binding-id>?
Type `<binding-id>` to confirm:
```

Revocation takes effect on the next request, including the next step of
jobs that are already running.

### 6. Disable or delete an account when someone leaves

Disable first. It is reversible and keeps the person's history and roles.

- **Disable** (row menu on **Members**, asks for an MFA check): every action
  of the account is refused at once, everywhere, including steps of their
  running jobs, their SFTP access and the tokens of service accounts they
  own. Their sessions and API keys end, their queued and running jobs are
  cancelled and the SFTP access they own is revoked. **Enable** restores
  access, but not the keys, jobs or SFTP access.
- **Delete** removes the account, its bindings, group memberships, passkeys
  and API keys. It asks for an MFA check and cannot be undone. The audit
  log keeps their past actions.

Neither is offered for your own account or for the last platform admin.

```sh
forge users disable dana
forge users enable dana
forge users delete dana
```

`disable` asks `yes` (or takes `--yes`). `delete` asks you to type the name
you gave (`dana`), and `--yes` cannot skip it. **Edit name** in the row
menu changes the display name.

**Members** lists people only. A service account never signs in to the console;
it uses API tokens, and you find it under **Service accounts**. Its row menu has
**Grant role**, **Show access**, **Revoke** *role · scope* and **Disable**.

The other tabs of **Team & access**: **Access** shows every resource a user
or group can reach and why, with groups and custom roles. A user's built-in
roles appear there as well, read-only: under **Built-in roles** above the
resource list, and on each resource they reach (bound there, or inherited
from a parent or the platform). Grant and revoke them from **Members**, or from
**Service accounts** for a service account.
Listing users on **Access** needs `user.manage`; with only `access.manage`
you manage groups and roles there. **Roles** is the permission matrix of
the built-in roles; **Service accounts** holds the accounts that own API
keys for CI, with their roles. The old `/members` and `/access` links open these tabs.

![The Team & access Members tab with a member's row menu open, showing Grant role, Show access, Revoke and Disable](../../../assets/screenshots/roles-and-access-member-menu.webp)

## Verify

- Ask the person to run `forge auth whoami`, or check their row on
  **Team & access → Members**, which also shows **Last active**:

  ```text
  user      dana
  name      Dana
  email     dana@example.com
  mfa       not verified
  role      operator on environment:<environment-id>
  ```

  The CLI prints role ids, so **Viewer** shows as `customer`.
- Lists such as `forge nodes list`, `forge jobs list` and
  `forge environments list` only contain what the caller may view. Sign in
  as the user and check that they see the expected environments and nodes.
- The user's sidebar shows only the pages their roles allow; see
  [What each role sees](/docs/guides/navigate-the-console/#what-each-role-sees).
- **Observe → Audit log** shows `user.create`, `role.grant` and
  `role.revoke`.

## Common mistakes

- **Binding on the cluster to give deploy rights.** Cluster bindings cover
  nodes only. Bind on the environment or the project.
- **Granting Platform admin for convenience.** It covers every workspace
  and plugins. Grant **Admin** on the workspace instead.
- **Deleting instead of disabling.** A deleted account cannot come back;
  a disabled one keeps its roles for later.
- **Sending the initial password in the same message as the username.**
  Share them over separate channels and ask the person to change it and set
  up MFA on first sign-in.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Verify it's you** appears when you grant a role or add a user (`403` `step_up_required`) | Handing out access needs an MFA-verified session | Enter your authenticator code or use your passkey. A user without an authenticator sets one up first under **Profile → Password & security** |
| `400` "scope must be platform, workspace, tenant, cluster, project or environment" | Another scope kind, such as `service:` | Use one of these scopes, or an [access profile](/docs/guides/access-profiles/) for services and nodes |
| `400` "platform_admin can only be bound at platform scope" | **Platform admin** on another scope | Bind it on `platform:root`, or grant **Admin** on the workspace |
| `404` "no user with that username or email" | The login does not match an account | Check the spelling; create the user first |
| Creating a user says **Only platform admins create users** (`403`) | Creating users needs `user.manage` on the platform; an **Admin** holds it only on their workspace | Ask a platform admin to create the account, then grant roles on a scope you manage |
| `forge access grant` fails with `403` as an **Admin** | The CLI reads the user list, which needs platform `user.manage` | Grant in the console, or use `forge api request` as shown in step 4 |
| `403` when granting a role | You lack `user.manage` on that scope | Ask a workspace or platform admin, or grant on a scope you manage |
| `confirmation_needs_terminal` from `forge access revoke` or `forge users delete` | The command ran without a terminal | Run it at a terminal, or use the console |
| A developer cannot open a port tunnel to a service (`no role or grant allows a tunnel`) | `network.tunnel` is held on the service's environment, not the cluster | Bind **Developer** or **Operator** on the environment, or create a grant under **Admin → Tunnels & SFTP → Grants** ([Open a port tunnel](/docs/guides/port-tunnels/)) |
| An operator on a cluster cannot see or deploy to an environment in it | Cluster bindings do not cover environments | Bind the role on the environment, the project or the workspace |
| `409` when creating an environment | The cluster already has an environment with that name | Choose another name, or use the existing environment |
| `400` when creating an environment | Name empty or longer than 100 characters, or the cluster or project is missing or unknown | Send a valid name, an existing cluster and an existing project |

## Next steps

- [Access profiles, groups and service accounts](/docs/guides/access-profiles/):
  custom roles, groups and CI identities.
- [Authorization](/docs/concepts/authorization/): how scopes and inheritance work.
- [`forge access`](/docs/reference/cli/access/) and
  [`forge users`](/docs/reference/cli/users/): every command and flag.
- [REST API](/docs/reference/rest-api/#registry): every registry endpoint.
- [Working inside a cluster](/docs/guides/clusters/): environments and services per cluster.
