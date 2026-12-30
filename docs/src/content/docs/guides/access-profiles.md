---
title: Access profiles, groups and service accounts
description: Give people, groups and automation exactly the access they need with access profiles, at any level from the workspace down to one service.
sidebar:
  order: 31
---

Use an access profile when none of the built-in roles fits: for example
"view the UAT cluster and manage its servers, but no terminal". Use a group
to give the same access to several people at once. Use a service account
for a CI pipeline or a script, so it runs as its own identity instead of as
a person. This guide walks through each task in the console and with the
[`forge` CLI](/docs/reference/cli/). For how profiles, groups, assignments
and service accounts work, see
[Authorization](/docs/concepts/authorization/#access-profiles).

In the console, an access profile is called a **role**. The built-in roles
(**Platform admin**, **Admin**, **Operator**, **Developer**, **DBA**,
**Auditor** and **Viewer**) also appear as read-only profiles, so you can
copy one and change the copy. **Viewer** is stored as `customer`; the CLI
and the API accept either name.

## Before you begin

| Task | Cedar action and scope | Built-in roles that hold it | MFA |
| --- | --- | --- | --- |
| Create, publish, duplicate and archive profiles | `access.manage` on the workspace | **Platform admin**, **Admin** | Yes |
| Create, rename and delete groups | `access.manage` on the workspace | **Platform admin**, **Admin** | Yes |
| Create, disable and enable service accounts, issue tokens | `access.manage` on the workspace | **Platform admin**, **Admin** | Yes |
| Assign a profile to a person, group or service account | `user.manage` on the scope, plus every action of the profile there | **Platform admin**, or **Admin** in that workspace | Yes |
| Add a group member | `user.manage` on the workspace, plus every action the group holds, at every scope where it is assigned | **Platform admin**, **Admin** | Yes |
| Remove an assignment, a group member or a token | `user.manage` on the assignment's scope (member and token: on the workspace) | **Platform admin**, **Admin** | No |

- "MFA: Yes" applies when the server requires MFA for guarded actions
  (see [Run Forge in production](/docs/guides/production-setup/#2-require-mfa-for-guarded-actions)).
  Set up an authenticator app or a passkey first; see
  [Multi-factor authentication](/docs/guides/mfa/). Removing access never
  asks for MFA, so it is never held up.
- You can only hand out what you hold. This is the escalation guard: an
  **Admin** cannot give someone an action the **Admin** role lacks, such as
  `system.update`.
- For the CLI, sign in first with `forge auth login`, as a person (not with
  an API key, which never holds MFA unless it is elevated). See
  [Sign in to the CLI](/docs/reference/cli/#sign-in).
- In the console, everything here is on **Admin → Team & access**
  (`/team`). The old `/access` address opens its **Access** tab.

## How the Access tab works

The **Access** tab of **Team & access** is one view of users, groups and
roles. Every change you make there is *staged* first and written only when
you apply it. This lets you prepare several related changes, read them back
as sentences, and apply them in one go.

![The Team & access Access tab with a user selected, the resource table with role tags, and the Review and Apply changes buttons](../../../assets/screenshots/access-profiles-user-access.webp)

1. Open **Admin → Team & access** and select the **Access** tab.
2. Pick **Users**, **Groups** or **Roles** in the **Principal** toggle, then
   pick an item in the list on the left.
   - For a user or a group, the right side lists resources with the
     **Roles here**. Roles held through a parent scope or a group are shown
     muted, because you change them where they are granted. Expand a row
     to see the actions allowed there. Turn off **Only with access** to see
     every resource, including those where the user holds nothing yet.
   - For a role, the right side shows its permissions and where it is
     **Assigned**.
3. Stage changes: **+ Add** on a resource row stages a role, **×** on a
   tag stages its removal, and the role pane stages permission edits.
   Staged tags are marked; **×** on a staged tag drops it again.
4. Select **Review**. The badge shows how many changes are staged. The
   **Review access changes** dialog reads each change as a sentence and, for
   a permission edit, shows how many people it affects. Drop any change you
   do not want.
5. Select **Apply changes** (or **Apply n changes** in the dialog). Forge
   runs the changes in order and shows a result per change. A change the
   server refuses stays staged with the reason and a **refused** badge; fix
   the cause or drop it.

The **Manage** menu holds the rest: **All roles**, **New role**,
**All groups**, **New group**, **Who has access…** (pick a resource to see
every user and group holding a role there), **Add user** and **Tokens (personal API keys)**, which opens your profile.

## Find the actions you need

A profile is a list of Cedar actions. Before you build one, list what
exists and which actions need MFA:

```sh
forge access catalog
```

Expected output (abridged; the full list has one row per action):

```text
ACTION          MFA  ROLES
view            no   platform_admin, workspace_admin, operator, developer, dba, …
server.manage   no   platform_admin, workspace_admin, operator
terminal.open   yes  platform_admin, workspace_admin, operator
…
```

`MFA` is `yes` for actions under the MFA guardrail. `ROLES` lists the
built-in roles that hold the action, by their stored ids (`customer` is
**Viewer**). The [Cedar schema](/docs/reference/cedar-schema/#actions) has
the same table with every action.

:::tip
Work out the actions from what the person must *do*, not from page names.
Restarting a service runs a job, so it needs `view`, `deploy` and
`job.create` at the service, not only `deploy`.
:::

## Create a profile

Create the profile with exactly the actions it should allow. Repeat
`--action` once per action:

```sh
forge access profiles create "UAT support" --action view --action server.manage \
  --description "UAT on-call: see and manage servers, no terminal"
```

The command prints the new profile, including its `id` and `revision`
(`1`). Names are 1 to 80 characters and unique.

To start from a built-in role instead, copy it and change the copy. Built-in
profiles are read-only, so this is the only way to adjust one:

```sh
forge access profiles duplicate Operator "Night operator"
```

In the console, on the **Access** tab, select **Manage → New role**, enter
a **Name** and **Description**, pick the permissions and select
**Create role**. To start from a built-in role, pick it under **Roles** and
select **Duplicate**. Permissions are grouped by area. Each area has
**None**, **Read**, **Write** and **Admin** presets, and you can tick
single actions. A preset selects only actions that exist now; it never
adds actions Forge introduces later, so a profile never grows by itself
after an upgrade.

## Give it to a person

1. Pick the scope. The assignment covers the scope and everything under it,
   so choose the narrowest one that does the job:

   | Console level | Scope argument | Covers |
   | --- | --- | --- |
   | Workspace | `workspace:<workspace-id>` | Everything in the workspace |
   | Project | `project:<project-id>` | Every environment of the project and their services |
   | Environment | `environment:<environment-id>` | The environment, its services and their jobs |
   | Service | `service:<service-id>` | One service and its jobs |
   | Cluster | `cluster:<cluster-id or name>` | The cluster and its nodes, not the environments placed in it |
   | Node | `server:<node-id>` | One node |

   Node-only actions such as `container.manage` act on nodes. You can still
   assign a profile that holds them at an environment or a cluster: they
   take effect on the nodes under that scope. See
   [Held over a scope](/docs/concepts/authorization/#held-over-a-scope).

2. Assign it. The first argument is a username, an email or a user id:

   ```sh
   forge access assignments add alice "UAT support" cluster:uat
   ```

   Without `--yes` the CLI asks first, on the terminal:

   ```text
   Give alice the profile UAT support at cluster:<cluster-id>?
   Type `yes` to continue:
   ```

   A cluster name is turned into its id before the question, so you see
   the exact scope you are granting. Type `yes`. Add `--yes` in scripts
   (it is required with `--non-interactive`).

3. For temporary access, add an expiry in minutes (1 to 525600). Forge
   removes the assignment within 30 seconds after it, so you do not have to
   remember to clean up:

   ```sh
   forge access assignments add bob "UAT support" cluster:uat --expires-in-minutes 480 --yes
   ```

The command prints the new assignment: its `id`, the `user_id`, the
`profile_id`, the `scope` and, with an expiry, `expires_at`. Keep the `id`
if you plan to remove the assignment by hand later.

In the console, on the **Access** tab, select **Users** and the person,
find the resource row, select **+ Add**, pick the role and an **Expiry**
(**Never expires**, **1 hour**, **8 hours**, **1 day**, **7 days**,
**30 days** or **90 days**), then **Review** and **Apply changes**.

### Example: let someone restart one service

To let `alice` see, restart and redeploy one service and nothing else:

1. Create a profile with the three actions a restart needs:

   ```sh
   forge access profiles create "Service restarter" --action view --action deploy --action job.create
   ```

2. Assign it at the service:

   ```sh
   forge access assignments add alice "Service restarter" service:<service-id> --yes
   ```

`alice` now sees the service in the services list, opens it, reads its
status and logs, and can start, stop, restart and deploy it. She sees no
other service in the environment.

:::note
A container service that mounts host paths outside its own folder
(privileged mounts) still needs `stack.privileged` on the environment to
deploy. An assignment at the service is not enough for that.
:::

## Give access to a group

A group gets profiles the way a person does, and every member holds them. A
user can be in many groups; their access is the union of everything they
hold directly and through each group. Use groups for rotas and teams, so
that joining or leaving is one change instead of many.

1. Create the group. Names are unique, ignoring case:

   ```sh
   forge access groups create uat-oncall --description "UAT on-call rota"
   ```

2. Assign profiles to it. With `--group`, the first argument is the
   group's name or id:

   ```sh
   forge access assignments add uat-oncall "UAT support" cluster:uat --group --yes
   ```

3. Add members:

   ```sh
   forge access groups add-member uat-oncall alice
   forge access groups add-member uat-oncall bob@example.com
   ```

4. Check the result:

   ```sh
   forge access groups list
   ```

   ```text
   ID                                    NAME        MEMBERS                               DESCRIPTION
   <group-id>                            uat-oncall  <alice-user-id>, <bob-user-id>        UAT on-call rota
   ```

   `MEMBERS` lists user ids, not names.

In the console, on the **Access** tab, select **Manage → New group**,
enter a **Name** and **Description** and select **Create group**. Then,
with the group selected under **Groups**, add roles with **+ Add** on
resource rows and members with **Add member** under **Members**, and apply
the changes. From a user, **Add to group** does the same.

:::caution
Adding someone to a group gives them every profile the group holds, at once,
wherever it is assigned. Check the group's assignments before you add a
member.
:::

## Run automation as a service account

1. Create the service account. Forge names it `svc-<name>`; the name is 3
   to 40 of `a-z`, `0-9` and `-`. It never signs in and can do nothing yet.
   You are its owner, the person who answers for it, unless you pass
   `--owner`:

   ```sh
   forge service-accounts create ci-deploy --description "GitHub Actions deploys"
   ```

2. Give it a profile at the narrowest scope that works, for example the
   environment it deploys to. Use the `svc-` name as the user:

   ```sh
   forge access assignments add svc-ci-deploy Developer environment:<environment-id> --yes
   ```

3. Issue a token and store it in your CI's secret store. Forge shows the
   secret once and keeps only a hash. Tokens expire after 90 days unless
   you pass `--expires-days` (1 to 3650) or `--never-expires`. The
   `umask` keeps the file readable by you only:

   ```sh
   (umask 077; forge -o json service-accounts token-create ci-deploy gha | jq -r '.result.secret' > gha.token)
   ```

   In table output the CLI also prints `Store this secret now; Forge shows it
   only once.` on stderr. The history keeps no output for this command, so
   the secret does not land in [`forge history`](/docs/guides/cli-history/).

4. In the pipeline, pass the token to the CLI or the API through an
   environment variable:

   ```sh
   export FORGE_SERVER=https://<forge-host>
   export FORGE_TOKEN="$(cat gha.token)"
   forge services deploy <service>
   ```

5. List the account's tokens to check the token exists, without secrets:

   ```sh
   forge service-accounts tokens ci-deploy
   ```

   ```text
   ID          NAME  PREFIX     ELEVATED  EXPIRES                  USED
   <token-id>  gha   <prefix>   no        <date 90 days from now>  -
   ```

   `USED` shows `-` until the pipeline makes its first call.

In the console, open **Team & access → Service accounts**: **New service
account** creates one, **Tokens** in its row menu issues and revokes
tokens, **Grant role** gives it a built-in role, **Show access** lists what it
can reach, and **Delete** removes the account after you type its name.
**Disable** deletes all its tokens at once, so an account you enable again needs
new ones.

:::caution
A token acts as the service account until it expires or you revoke it.
Keep each account's profile as narrow as the job allows, issue one token per
pipeline, and revoke tokens you no longer use. A normal token never holds
MFA, so MFA-guarded actions (terminals, package installs, vault reveals, and
revoking or removing a node) stay out of reach of automation unless the
token is elevated (`--elevated`, with `[security] allow_elevated_tokens`
on) or MFA is not required on the server.
:::

To limit one token to fewer actions than the account holds, add
`--allow <kind>:<id>=<action>[,<action>…]` when you create it; see
[Restrict an API key](/docs/guides/settings-and-api-keys/#restrict-an-api-key).

A deploy webhook can run as a service account too, without a token: choose
it under **Run as** when you create the webhook, or let Forge make one that
may deploy only the webhook's target. See
[Who a delivery runs as](/docs/guides/deploy-webhooks/#who-a-delivery-runs-as).

## Change a profile

A change publishes a new revision, and every assignment moves to it at
once. Preview first, so you know who is affected.

1. Preview the change. `--action` is the *full* new list, not the actions
   to add:

   ```sh
   forge -o json access profiles publish "UAT support" --action view --dry-run
   ```

   The result shows `added` and `removed` actions, how many `assignments`
   and `users` it affects (group members included), and `blocked`: the
   scopes where you lack an added action and the publish would be refused.

2. Publish it:

   ```sh
   forge access profiles publish "UAT support" --action view --yes
   ```

In the console, pick the role under **Roles** and change its permissions.
The edit is staged as a new revision; **Review** shows how many people it
affects before you apply it. Built-in roles are read-only.

## Remove access

In the console, select **×** on the role tag or member tag, then **Review**
and **Apply changes**. With the CLI:

| To remove | Command | What it asks |
| --- | --- | --- |
| One assignment | `forge access assignments remove <assignment-id>` | Type the assignment id |
| One group member | `forge access groups remove-member uat-oncall alice` | Type the user as you gave it |
| A whole group | `forge access groups delete uat-oncall` | Type the group name as you gave it |
| A whole profile | `forge access profiles archive "UAT support"` | `yes`, or pass `--yes` |
| One token | `forge service-accounts token-revoke ci-deploy <token-id>` | Type the token id |
| A service account, for now | `forge service-accounts disable ci-deploy` | `yes`, or pass `--yes` |
| A service account, for good | `forge service-accounts delete ci-deploy` | Type the account's name, `svc-ci-deploy` |

Deletes, removes and revokes ask you to retype the name or id at a
terminal. `--yes` cannot skip that question: the CLI prints a note and asks
anyway, and with no terminal it refuses with `confirmation_needs_terminal`.
See [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation).
For example:

```text
$ forge access assignments remove <assignment-id>
Remove assignment <assignment-id>?
Type `<assignment-id>` to confirm:
```

What each removal does:

- Removing a member ends their access through the group at once.
- Deleting a group removes its assignments, and every member loses access
  through it at once.
- Archiving a profile makes all its assignments stop granting at once.
- Disabling a service account revokes all its tokens at once. Enabling it
  later needs new tokens.

## Verify

- `forge access assignments list` shows the assignment with its user or
  group, profile, scope and expiry:

  ```text
  ID               USER          GROUP       PROFILE       KIND     SCOPE         EXPIRES
  <assignment-id>  <user-id>     -           <profile-id>  cluster  <cluster-id>  -
  ```

- `forge access effective alice service:<service-id> --allowed` lists
  every action `alice` holds there, then the assignments behind them,
  direct or through a group:

  ```text
  user_id  <alice-user-id>
  scope:
    kind  service
    id    <service-id>
  actions:
    ACTION      ALLOWED
    view        yes
    deploy      yes
    job.create  yes
  sources:
    - assignment_id  <assignment-id>
  …
  ```

  Each entry under `sources` names the `profile_name`, its `scope`, and
  `via` (`direct` or `group`, with the group's name).
- In the console, on the **Access** tab, pick the user and expand the
  resource row. **Manage → Who has access…** lists everyone with a role on
  a resource.
- The person, or the pipeline with its token, can do what the profile
  allows at that scope and is refused (`403`) for anything else.
- **Observe → Audit log** shows `access.profile.create`,
  `access.profile.publish`, `access.assign`, `access.group.create`,
  `access.group.member.add`, `service_account.create` and
  `service_account.token.create`. Removals show as `access.unassign`,
  `access.group.member.remove`, `access.group.delete`,
  `access.profile.archive`, `service_account.token.revoke` and
  `service_account.delete`.

## Common mistakes

- **Assigning at the cluster to give access to an environment.** A cluster
  scope covers the cluster's nodes, not the environments placed in it or
  their services. Assign at the environment or the project instead.
- **Giving `deploy` alone.** Restarts, redeploys and rollbacks run as jobs
  and also need `job.create`, and every page needs `view`.
- **Treating `--action` on `publish` as "add".** It replaces the whole
  list. Run `--dry-run` and read `removed` before you publish.
- **Adding a member before checking the group's assignments.** The new
  member gets every profile the group holds, everywhere, at once.
- **One token shared by several pipelines.** Revoking it breaks all of
  them, and the audit log cannot tell them apart. Issue one token per
  pipeline.
- **Expecting a CI token to open a terminal or install a package.** Those
  actions need MFA, which a normal token never holds.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `403` `step_up_required` when creating, publishing, assigning or adding a member | These need an MFA-verified session | Step up with your authenticator code or passkey (`forge auth step-up` in the CLI), then try again |
| `403` `escalation` when assigning | The profile holds an action you don't hold at that scope | Ask someone who holds it there, or assign a narrower profile |
| `403` `escalation` when adding a group member | The group holds actions you don't hold at one of its scopes; the message names the scope and the actions | Ask someone who holds them there to add the member |
| `forge access groups add-member` or `remove-member` fails with `403` for an **Admin** | These commands look the person up in the user list, which needs `user.manage` on the platform (`forge access grant`, `effective` and `assignments add` send the name to the server instead) | Add the member in the console, or ask a platform admin |
| `400` "give a group_id or a user, not both" | The request named a group and a user | Send one of `group_id`, `user_id` or `login` |
| `409` "a group named … exists" | Group names are unique, ignoring case | Choose another name |
| `409` `escalation` when publishing | The new revision adds an action you lack at a scope where the profile is assigned | Run it with `--dry-run` to see the `blocked` scopes |
| `409` "built-in profiles are read-only" | Built-in profiles mirror the roles | Duplicate it and change the copy |
| `409` "the profile is at revision N now" | Someone published meanwhile | Look at it with `forge access profiles show`, then publish again |
| `no access profile \`…\`` (exit code `6`) | The name does not match a profile exactly | Run `forge access profiles list` and copy the name, or use the id |
| `confirmation_needs_terminal` | A remove, delete or revoke ran without a terminal (a pipe, CI) | Run it at a terminal, or remove the access in the console |
| A person with a profile at one service can't restart it | A restart runs as a job: it needs `view`, `deploy` and `job.create` at the service | Add the missing actions; check with `forge access effective` |
| A change shows **refused** after **Apply changes** | The server refused it, for example `escalation` or `step_up_required`; the reason is under the change | Fix the cause and apply again, or drop the change |
| A pipeline gets `401` | Its token expired or was revoked, or the account is disabled | Issue a new token, or enable the account |
| A pipeline gets `403` for an MFA-guarded action | Tokens never hold MFA unless elevated | Do that step in the console, or as a person with the CLI |

## Next steps

- [Authorization](/docs/concepts/authorization/#access-profiles): the model.
- [`forge access`](/docs/reference/cli/access/) and
  [`forge service-accounts`](/docs/reference/cli/service-accounts/): every command
  and flag.
- [Roles and access](/docs/guides/roles-and-access/): the built-in roles.
- [Restrict an API key](/docs/guides/settings-and-api-keys/#restrict-an-api-key):
  limit a personal token to some actions and scopes.
