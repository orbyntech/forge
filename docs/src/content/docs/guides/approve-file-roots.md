---
title: Approve file roots
description: Give operators file access to one service or container directory instead of the whole node, from the console or the forge CLI.
sidebar:
  order: 17
---

This guide shows you how to approve a service or container directory as a
file root. Operators then browse, and if you allow it change, files in that
directory without access to the rest of the node.

A root is the top folder a person can open in the **Files** tab. The whole
node is one root (`node`), and only administrators may open it. Every other
root is a directory that an administrator approved. Roots are how you give
someone the files of one app without giving them `/etc`, `/root` or another
app's data. For the model, see [File explorer: roots](/docs/concepts/file-explorer/#roots).

## Before you begin

- You need `file.admin` on the node: the **Platform admin** or **Admin**
  role, with an MFA-verified session. Approving and removing roots change
  who can reach which files, so Forge asks for your code.
- The directory must exist and must not be a
  [protected path](/docs/concepts/file-explorer/#protected-paths).
- Container roots need a Linux node with Docker and a running container. You
  need its full 64-character id. Run this on the node:

  ```sh
  docker inspect --format '{{.Id}}' <container-name>
  ```

- For a native app's folder on Linux you usually need no approval: Forge
  creates a writable app root as soon as the app is placed on the node. See
  [Services](/docs/guides/services/). Approve one by hand only if you
  removed it, or for a read-only root.
- A node has one root per kind and folder. Approving a folder that is
  already a root fails with `409`; remove the existing root first to change
  it.

## Approve a root in the console

1. **Open the node's files.** Go to **Infrastructure → Nodes**, select the
   node and open the **Files** tab. Roots belong to one node, so you start
   from the node whose directory you want to share.
2. **Open the roots dialog.** Select **Roots** in the bar at the top of the
   tab. The **File roots** dialog lists the roots already approved on this
   node. The button appears only when you hold `file.admin` on the node.

   <!-- screenshot: the File roots dialog on a Linux node, with one approved service directory in the list and the empty approval form below it -->

3. **Choose the kind.** In **Kind**, pick **Service directory** for a
   folder on the node, or **Container directory** for a path inside a
   container. **Container directory** is offered only on Linux nodes.
4. **Name it.** Enter a **Label**, such as `web app`. Operators see the
   label in the root list, so name the app or the purpose, not the path.
5. **For a container, enter the container.** Paste the full id in
   **Container id**. Forge binds the root to that exact container, so a
   recreated container does not inherit access by accident.
6. **Enter the path.** Fill in **Directory** for a service directory, such
   as `/srv/app` on Linux or `/D:/sites/app` on Windows, or **Path inside
   the container**, such as `/usr/share/nginx/html`. For a native app on
   Linux, enter the app's folder itself:
   `/srv/forge/apps/<environment>/<app>`.
7. **Decide whether operators may change files.** Leave **Read-only**
   ticked unless operators must create, change or delete files there. A
   read-only root refuses every change, whatever role a person has.
8. **Approve.** Select **Approve root** and enter your code if asked. A
   **Root approved** notice appears and the root joins the list in the
   dialog.

:::caution
A read-write root lets operators create, change and delete files in it.
Approve the narrowest directory that does the job. A broad one such as `/`
gives them most of the node.
:::

## Approve a root with the CLI

The `forge nodes files roots` commands call the same endpoints as the
console, with the same checks. See
[`forge nodes files roots add`](/docs/reference/cli/nodes-files/#forge-nodes-files-roots-add).

1. **List the roots that exist.** This shows what operators can already
   open, so you do not approve a folder twice:

   ```sh
   forge nodes files roots <node-name>
   ```

   ```text
   ID                           KIND     LABEL            PATH      ACCESS
   node                         node     Node filesystem  /         read-write
   fr_3f9a1c2b4d5e6f708192a3b4  service  reports          /srv/rpt  read-only
   ```

   `ACCESS` says whether the root itself allows changes. Each person's own
   permissions still apply on top.

2. **Approve a service directory.** A new root is read-only unless you
   pass `--writable`:

   ```sh
   # Read-only
   forge nodes files roots add <node-name> /srv/app --label "web app"

   # Writable, and linked to its service so `forge services files` finds it
   forge nodes files roots add <node-name> /srv/app --label "web app" --writable --service <service-id>
   ```

   The CLI prints the new root:

   ```text
   created_at    2026-12-22 10:15:02 UTC
   created_by    user:<user-id>
   id            fr_7c41e0a9b2d3f4e5a6b7c8d9
   kind          service
   label         web app
   read_only     no
   server_id     <node-id>
   service_id    <service-id>
   spec:
     base  /srv/app
     kind  dir
   workspace_id  <workspace-id>
   ```

3. **Or approve a container directory.** Pass the full container id:

   ```sh
   forge nodes files roots add <node-name> /usr/share/nginx/html \
     --kind container --container <container-id> --label "nginx html"
   ```

4. **Remove a root you no longer need.** The CLI asks you to type the root
   id. `--yes` cannot skip this, so a script cannot remove a root by
   accident (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)):

   ```text
   $ forge nodes files roots remove <node-name> fr_7c41e0a9b2d3f4e5a6b7c8d9
   Remove root fr_7c41e0a9b2d3f4e5a6b7c8d9 from <node-name>? Files stay; access through this root ends.
   Type `fr_7c41e0a9b2d3f4e5a6b7c8d9` to confirm:
   ```

   The files stay on the node. Only access through the root ends.

When the CLI needs an MFA check it asks for your code on the terminal. With
`--non-interactive` it exits with `5`; run `forge auth step-up` first.

## Roots on a native app's folder (Linux)

A root on exactly `/srv/forge/apps/<environment>/<app>` is an
[app root](/docs/concepts/file-explorer/#app-roots). Every operation on it runs on
the node as the app's account (`<environment>-<app>`), not as root, and so does
[SFTP access](/docs/guides/sftp-access/) to it. Roots you approved on an app's
folder earlier switch to this on their own. Forge does this so a person who
edits an app's files can never create a file the app cannot read, or reach
outside the app through a link.

What changes for people who use the root:

- New files and uploads belong to the app's account.
- **Owner** in **Permissions** is refused. Permission bits work, but setuid
  and setgid are removed.
- The `.forge` folder (the app's launcher, owned by root) cannot be opened,
  changed, renamed or deleted, and the app's folder itself cannot be moved or
  deleted.
- Files that root created in the folder earlier stay owned by root, and are
  read-only through the explorer.
- The trash and revisions are kept per app and removed when you remove the
  app.

Forge refuses a root on a folder that holds app folders (`/srv`,
`/srv/forge`, `/srv/forge/apps`, `/srv/forge/apps/<environment>`) or on a
folder inside an app's folder, such as
`/srv/forge/apps/<environment>/<app>/public`. Approve the app's folder itself.
The permissions are the same as for any root: `file.read`, `file.write`,
`file.delete` and `file.admin` on the node.

## Verify

- The root appears in the **File roots** dialog and in the root list at the
  top of the **Files** tab, under **Services** or **Containers**.
- `forge nodes files roots <node-name>` lists it with the access you chose.
- An operator on the node sees the root and nothing else. Ask one to open
  the **Files** tab, or sign in as one and run
  `forge nodes files ls <node-name> / --root <root-id>`.
- **Observe → Audit log** shows `file.root.create` with the root. For an
  app root, its `spec` is `{"kind":"app","environment":"<environment>","app":"<app>"}`,
  and later file events on it carry `app` and `as_reported`, the account
  the node used.
- For an app root, upload a test file and check its owner on the node:

  ```sh
  ls -l /srv/forge/apps/<environment>/<app>/<file>
  ```

  The owner is the app's account, such as `<environment>-<app>`.

To remove a root in the console, open **Roots** and select the bin icon next
to it, or select **Remove root** next to the root's name in the root bar.

## Common mistakes

- **Approving a parent folder "to be safe".** A root on `/srv` or `/var/www`
  gives operators every app below it. Approve one folder per app.
- **Leaving a container root on a short id.** `docker ps` prints 12
  characters; Forge needs all 64. Use `docker inspect`.
- **Expecting a container root to survive a redeploy.** A redeploy creates a
  new container with a new id, and the root stops working. Approve the new
  container's directory, or use a bind-mounted host folder as a service
  directory instead.
- **Unticking Read-only for a person who only needs to look.** Read-write is
  the root's ceiling, not a grant: a person's role still decides, but you
  lose the guarantee that nothing changes.
- **Approving a subfolder of an app, such as its `public` folder.** Forge
  refuses it. Approve the app's folder itself.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Roots** is missing from the root bar | You lack `file.admin` on the node | Ask for the **Admin** role on the node, its cluster or the workspace |
| `step_up_required`, or the CLI exits with `5` | Approving needs MFA | Enter a code when asked, or run `forge auth step-up` before a non-interactive run |
| `protected path (…) cannot be a root` | The directory holds keys, credentials or virtual files | Choose another directory |
| `the root must be a directory` or `was not found` | The path does not exist, or is a file or link | Check the path on the node |
| `a container root needs the full 64-character container id` | A short id or a name was given | Use the full id from `docker inspect` |
| `container roots need a Linux node` | Container roots are not supported on Windows | Use a service directory |
| The root stops working after a redeploy | The container was recreated with a new id | Approve the new container's directory |
| `` `/srv/forge/apps` holds native apps' folders; approve one app's folder (/srv/forge/apps/<environment>/<app>) instead `` | The directory is `/srv`, `/srv/forge`, `/srv/forge/apps` or an environment folder, which hold several apps' folders | Approve one app's folder |
| `` `…` is inside a native app's folder; approve the app's folder itself (/srv/forge/apps/<environment>/<app>) `` | The directory is below an app's folder, such as its `public` folder | Approve the app's folder named in the message. A root approved earlier on such a folder shows the same message when used: remove it and approve the app's folder |
| `<environment>/<app> has no account on this node yet; deploy the app first` | The app is not placed on this node, its prepare job failed, or its account was removed by hand | Place the app on this node, or run the `prepare` action, then approve the root again |
| `more than one account claims to be <environment>-<app>'s (…)` | An account Forge did not create imitates the app's account | Remove the account Forge did not create, on the node |
| `app roots need a Linux node` | App roots exist only on Linux nodes | Use a service directory on the Windows node |
| `` this folder is already a root on this node (`fr_…`, …) `` | The folder is approved already, by hand or automatically for its app | Use the existing root, or remove it first to approve it with other settings |
| `confirmation_needs_terminal` from `roots remove` | The command ran without a terminal, for example in CI | Run it in a terminal and type the root id, or remove the root in the console |

## Next steps

- [File explorer](/docs/concepts/file-explorer/#roots): what roots cover.
- [App roots](/docs/concepts/file-explorer/#app-roots): how a root on an app's
  folder runs as the app's account.
- [Browse files on a node](/docs/guides/browse-files/): what operators see.
- [Edit and manage files](/docs/guides/manage-files/): what you can change in a
  root.
- [Roles and access](/docs/guides/roles-and-access/): grant **Operator** on a node.
