---
title: Browse files on a node
description: Browse directories, view text files and download files on a Linux or Windows node from the console or the forge CLI.
sidebar:
  order: 15
---

This guide shows you how to browse a node's filesystem, read a file and
download it, from the **Files** tab or with `forge nodes files`, without
opening a terminal or an SSH session on the node.

Reading files through Forge is checked and audited like any other action:
Forge decides which folders you may open, refuses protected paths such as
private keys, and records every directory you list and every file you read.

## Before you begin

- To browse the whole node you need `file.read` and `file.node` on it: the
  **Platform admin** and **Admin** roles. MFA is not required to read.
- Operators have `file.read` only: they see the service and container
  directories an administrator approved. See
  [Approve file roots](/docs/guides/approve-file-roots/).
- The node runs Debian/Ubuntu, a RHEL-like distribution or Windows, with an
  agent that allows the `files` command (the default).
- The node is online. Forge reads files through the node's agent; there is
  no copy on the control plane.
- For the CLI: `forge` is installed and signed in. See
  [Command line](/docs/reference/cli/).

:::caution
The `node` root covers the node's whole filesystem except
[protected paths](/docs/concepts/file-explorer/#protected-paths).
:::

## Browse in the console

1. **Open the node.** Go to **Infrastructure → Nodes** and select the node.
2. **Open the Files tab.** Select **Files**. If you can open more than one
   root, choose it in the **Root** list at the top left; roots are grouped
   under **Node**, **Services** and **Containers**. The node root opens at
   `/` on Linux and lists the drives on Windows. An approved root opens at
   its own top folder, so you never see what is above it.

   ![The Files tab of a Linux node with the root, the breadcrumbs, the go-to-path box and a directory listing](../../../assets/screenshots/browse-files-node-files.webp)

3. **Open a folder.** Select a folder to open it. Use the breadcrumbs or
   **Up one level** to go back.
4. **Jump to a path.** Type it in the path box and press <kbd>Enter</kbd>,
   for example `/var/log` or `/C:/inetpub/logs`. On Windows, the drive is
   the first part of the path, written `/C:`.
5. **Show hidden entries.** Select **Show hidden files** to include
   dotfiles and Windows hidden files. They are hidden by default to keep
   listings short.
6. **Read a file.** Select it. Text files up to 2 MB open in the editor
   (read-only if you can't change the root); text up to 50 MB can be paged
   with **Load more**; images show a preview. Larger files download only,
   because the browser would struggle to show them.
7. **Download it.** Select the download icon on a row or in the viewer.

## Browse with the CLI

1. **See which roots you can open.** Operators need a root id for every
   other command; administrators can leave it out and use the whole node:

   ```sh
   forge nodes files roots <node-name>
   ```

   ```text
   ID                           KIND     LABEL            PATH      ACCESS
   node                         node     Node filesystem  /         read-write
   fr_3f9a1c2b4d5e6f708192a3b4  service  web app          /srv/app  read-only
   ```

   You see the `node` row only with `file.node`.

2. **List a directory.** Paths are relative to the root and start with `/`:

   ```sh
   # In the whole-node root (administrators)
   forge nodes files ls <node-name> /var/log

   # In an approved root, including hidden entries
   forge nodes files ls <node-name> / --root fr_3f9a1c2b4d5e6f708192a3b4 -a
   ```

   ```text
   KIND     MODE       OWNER  GROUP  SIZE    MODIFIED          NAME
   symlink  rwxrwxrwx  root   root   0       2026-12-18 23:51  README
   dir      rwxr-xr-x  root   root   0       2026-12-20 07:36  apt
   file     rw-r--r--  root   root   211311  2026-12-20 07:36  dpkg.log
   ```

   `MODE`, `OWNER` and `GROUP` are filled in on Linux only. A directory
   with more than `--limit` entries (default `1000`) prints
   `showing 1–1000 of <total> · next: --offset 1000` on stderr; run the
   command again with that offset.

3. **Check a file before you read it.** `stat` shows its size and the
   `version` token you need later to change it safely:

   ```sh
   forge -o json nodes files stat <node-name> /etc/hostname | jq '.result | {path, version, size: .entry.size}'
   ```

   ```json
   {
     "path": "/etc/hostname",
     "version": "802-40d27-6-6af4ff9f.2f516076-6af4ff9f.2f516076",
     "size": 6
   }
   ```

4. **Print a text file.** `cat` stops after 10 MiB unless you raise
   `--max-bytes`, so a large file does not flood your terminal:

   ```sh
   forge nodes files cat <node-name> /etc/hostname
   ```

5. **Download a file.** The CLI writes to a temporary file and renames it
   when the download is complete, so you never keep half a file. It refuses
   to overwrite a local file unless you pass `--force`:

   ```sh
   forge nodes files download <node-name> /var/log/dpkg.log ./dpkg.log
   ```

   ```text
   bytes  211311
   file   ./dpkg.log
   ```

6. **Check the download.** Compare the hash the node computes with your
   copy:

   ```sh
   forge -o json nodes files hash <node-name> /var/log/dpkg.log | jq -r .result.sha256
   sha256sum ./dpkg.log
   ```

For a service, `forge services files ls <service>` finds the service's root
on each node it runs on, so you do not need the root id. See
[`forge services files ls`](/docs/reference/cli/services/#forge-services-files-ls).

## Verify

- The breadcrumbs show the path you opened, and the footer shows the number of
  entries.
- **Observe → Audit log** shows a `file.list` event for each directory you opened and a
  `file.read` or `file.download` event for each file.
- The SHA-256 of your download matches `forge nodes files hash`.

## Common mistakes

- **Using a node path in an approved root.** In a root on `/srv/app`, the
  file `/srv/app/config.yml` is `/config.yml`. Paths are always relative to
  the root.
- **Leaving out `--root` as an operator.** Without it the CLI uses the
  `node` root, which needs `file.node`, and you get `forbidden`.
- **Writing Windows paths with backslashes or a bare drive.** Write
  `/C:/Users`, not `C:\Users`.
- **Following a link.** Forge does not follow symbolic links, junctions or
  mount points. Open the link's target path directly.
- **Downloading a very large file through the console.** The console relays
  at most 512 MiB. Use [temporary SFTP access](/docs/guides/sftp-access/).

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| The **Files** tab shows **No file roots** | You have no root: not `file.node`, and no directory is approved for you | Ask an administrator to approve a directory, or for the **Admin** role |
| An error says `forbidden`, or the CLI exits with `4` | You lack `file.read` on the node, or you used the `node` root without `file.node` | Ask for the **Operator** role on the node, its cluster or workspace; pass `--root <root-id>` |
| `the container is not running` | A container root needs its container running | Start the container |
| `the container was replaced` | The container was recreated; roots are bound to its id | Approve the new container's directory |
| `protected path (…)` | The path holds keys, credentials or virtual files | This is by design; see [protected paths](/docs/concepts/file-explorer/#protected-paths) |
| `… is a link …; Forge does not follow links` | The path goes through a symbolic link, junction or mount point | Open the link's target path directly; the listing shows it after `→` |
| `the node did not answer in time`, or the CLI exits with `8` | The node is offline, or its agent is older than the control plane | Check the node's status; [update the agent](/docs/guides/update-agents/) |
| `this node's agent does not support the file explorer` | `files` is missing from `allowed_commands` in the agent's `agent.toml` | Add `"files"` and restart the agent, or re-run the node installer |
| A download stops with an error | The file changed while it downloaded | Download it again |
| `files over 512 MiB cannot be downloaded through the console; use SFTP access` | The console relays at most 512 MiB | Use [temporary SFTP access](/docs/guides/sftp-access/) |
| `` forge: stopped at 10485760 bytes (use --max-bytes or `files download`) `` on stderr | `cat` stops at 10 MiB | Use `download`, or raise `--max-bytes` |
| `download` refuses to write | The local file exists | Choose another name, or pass `--force` |

## Next steps

- [File explorer](/docs/concepts/file-explorer/): checks, confinement and limits.
- [Edit and manage files](/docs/guides/manage-files/): save, upload, move, delete and search.
- [`forge nodes files`](/docs/reference/cli/nodes-files/): every command and flag.
- [REST API: Files](/docs/reference/rest-api/#files): the endpoints behind this tab.
- [Roles and access](/docs/guides/roles-and-access/): grant **Operator** on a node.
