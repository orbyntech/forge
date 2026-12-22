---
title: Edit and manage files
description: Edit, create, upload, copy, move, delete, restore, compress and search files on a node from the Files tab or the forge CLI.
sidebar:
  order: 16
---

This guide shows you how to change files on a node: edit and save, create
files and folders, upload, copy, move, delete and restore, compress and
extract, change permissions, and search. Each task has console steps and the
matching `forge nodes files` commands.

Every change goes through the node's agent. Forge checks your permissions on
each request, refuses protected paths, never overwrites a file someone else
changed since you read it, and writes an audit event for each change.

## Before you begin

- You need `file.write` (and `file.delete` for moves and deletes) on the
  node, through the **Operator**, **Admin** or **Platform admin** role. For
  the whole-node root you also need `file.node` (**Admin** and
  **Platform admin** only).
- Changes need an MFA-verified session. Set up an authenticator or a passkey
  first; see [Multi-factor authentication](/docs/guides/mfa/). The console
  asks for a code the first time you change something. The CLI asks on the
  terminal; with `--non-interactive` it exits with `5`, so run
  `forge auth step-up` first in scripts.
- The root you work in must not be read-only. See
  [Approve file roots](/docs/guides/approve-file-roots/).
- In the CLI, paths are relative to the root, and `--root <root-id>` picks
  an approved root. Without `--root` the command uses the whole node. Find
  root ids with `forge nodes files roots <node-name>`.

## Edit a file

**In the console:**

1. Go to **Infrastructure → Nodes**, select the node and open the **Files**
   tab.
2. Select a text file up to 2 MB. It opens as a preview: highlighted code,
   rendered Markdown or pretty JSON.
3. Select **Edit**, then edit it. Use <kbd>Ctrl</kbd>+<kbd>F</kbd> to find
   and replace and <kbd>Alt</kbd>+click for more cursors. Pick another
   syntax in the language list if the detected one is wrong.
4. Select **Save** or press <kbd>Ctrl</kbd>+<kbd>S</kbd>.

The header shows **Saved**, or **Saved · Validated** for JSON that parsed.
Forge keeps the file's encoding, line endings, owner and permissions, so a
service that reads the file sees no change other than yours.

If someone changed the file since you opened it, Forge does not overwrite
it. In a wide panel the editor shows the file as it is now on the left and
your edit on the right; merge your changes on the right. In a narrow panel
it shows one inline diff instead: red lines are only in the file now, green
lines only in your edit, and you edit the merged text in place. The note
above the editor says which layout you see. Then select **Save merged
version**, or select **Discard mine and reload**.

![The file editor's conflict view after a save that clashed with a newer version of the file](../../../assets/screenshots/manage-files-merge-view.webp)

**With the CLI:** read the file's `version` first, then save with
`--if-version`. The node replaces the file only if it still has that
version, the same protection the console gives you:

```sh
v=$(forge -o json nodes files stat <node-name> /srv/app/app.env | jq -r '.result.version')
forge nodes files cat <node-name> /srv/app/app.env > app.env
# edit app.env
forge nodes files save <node-name> /srv/app/app.env --from ./app.env --if-version "$v"
```

```text
path      /srv/app/app.env
replaced  yes
size      214
version   <new-version>
```

Without `--if-version`, `save` only creates a new file and refuses an
existing one. That stops you from overwriting a file you never read.
`save` takes at most 2 MiB; use `upload` for larger files.

## Go back to an earlier version

Forge keeps the last 10 versions saved through Forge, for up to 30 days, so
a bad edit can be undone without a backup.

1. Open the file and select **Revisions** (the clock icon).
2. Select **Load** next to a version. It opens as an unsaved change.
3. Select **Save** to restore it.

From the CLI, list the revisions to see what exists:

```sh
forge nodes files revisions <node-name> /srv/app/app.env
```

```text
path  /srv/app/app.env
revisions:
  ID  SAVED_AT                 SIZE
  2   2026-12-22 09:41:10 UTC  209
  1   2026-12-21 16:02:55 UTC  198
```

Container roots keep no revisions.

## Create a folder or a file

1. Open the folder that should contain it.
2. Select **New folder** or **New file** and enter the name.
3. For a file, edit it and select **Save**; it is created then.

```sh
# A folder, with missing parents (an existing folder is not an error)
forge nodes files mkdir <node-name> /srv/app/releases/next -p

# An empty file (fails if it exists)
forge nodes files touch <node-name> /srv/app/maintenance.flag
```

```text
created  2
path     /srv/app/releases/next
```

`created` counts the folders the node made.

## Upload files and folders

**In the console:**

1. Open the destination folder.
2. Select **Upload**. In the **Upload** dialog, drop files or folders on the
   drop zone, or select **choose files** (or focus the zone and press
   <kbd>Enter</kbd>) to pick files. **Upload a folder…** picks a whole
   folder. You can also drag files and folders straight onto the list; the
   dialog opens with them.
3. Uploads start right away, two files at a time; the rest wait as
   **Queued**. Each row shows the size, a progress bar with the percentage,
   the speed and the time left, then **Verifying** while the node checks the
   SHA-256, and **Done**. Keep adding files while others upload.
4. Select **×** on a row to cancel it, or **↻** to retry one that **Failed**.
   **Clear finished** removes done and cancelled rows.

The listing refreshes as each file finishes. Select **Hide** to close the
dialog while uploads run: they continue, and a chip such as
`2 uploading · 45%` next to **Upload** reopens it. The chip turns red with
`1 failed` when an upload needs attention. Leaving the node page cancels
running uploads, and the browser asks before you close the tab.

Uploads never overwrite an existing file: a name conflict fails that row with
`the destination already exists`. Rename or move the existing file, then
retry. Folder structure is kept. Each upload is checked with SHA-256 before
it appears, so a file is never half-written.

**With the CLI:** the CLI sends the file in chunks, the node checks the
SHA-256, then moves the file into place.

```sh
# A new file
forge nodes files upload <node-name> ./site.tar.gz /srv/app/site.tar.gz

# Replace an existing file
forge nodes files upload <node-name> ./app.env /srv/app/app.env --overwrite
```

Progress shows on stderr, then the result:

```text
100%  52428800/52428800 bytes
path      /srv/app/site.tar.gz
replaced  no
size      52428800
version   <version>
```

A replaced file keeps its owner and mode, without setuid and setgid.
Uploads are limited to 50 GiB.

## Rename, copy and move

Right-click a row, or focus it and press <kbd>Shift</kbd>+<kbd>F10</kbd> or the
menu key, to open the same actions as **⋯**. Right-clicking empty space in the
list offers **New folder**, **New file**, **Upload files…**, **Upload folder…**,
**Copy path**, **Show hidden files** and **Refresh**.

1. Select **⋯** at the end of a row, or select the row and press
   <kbd>F2</kbd> to rename.
2. Choose **Rename**, **Copy to…** or **Move to…** and enter the new name or
   the destination path inside the root.
3. To replace an existing destination, select **Replace the destination if
   it exists**. It is off by default so a typo cannot overwrite a file.

```sh
# Rename in place (the new name stays in the same folder)
forge nodes files rename <node-name> /srv/app/config.yml config.old.yml

# Move or copy within the root
forge nodes files mv <node-name> /srv/app/site /srv/app/site-old
forge nodes files cp <node-name> /srv/app/app.env /srv/app/app.env.bak
```

```text
from  /srv/app/site
kind  dir
to    /srv/app/site-old
```

Moves and copies stay inside one root. Copies are limited to 10,000 entries
or 1 GiB.

## Delete and restore

**In the console:**

1. Select **⋯** → **Move to trash**, or select the row and press
   <kbd>Delete</kbd>. **Delete permanently** (or <kbd>Shift</kbd>+<kbd>Delete</kbd>)
   skips the trash.
2. To restore, select **Trash**, find the entry and select **Restore**. The
   original folder must still exist.

**With the CLI:** `rm` moves the entry to the node's trash unless you pass
`--permanent`. Every CLI delete asks you to type the path as you gave it,
read from the terminal; `--yes` cannot skip it (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).
A person must agree to a delete, not a piped answer:

```text
$ forge nodes files rm <node-name> /srv/app/old.log
Move to trash /srv/app/old.log on <node-name>?
Type `/srv/app/old.log` to confirm: /srv/app/old.log
path      /srv/app/old.log
size      18027
trash_id  <trash-id>
```

To restore it, find the entry in the trash and restore it by id:

```sh
forge nodes files trash list <node-name>
forge nodes files trash restore <node-name> <trash-id>
```

```text
ID          PATH              KIND  SIZE
<trash-id>  /srv/app/old.log  file  18027
```

```text
path      /srv/app/old.log
restored  yes
```

`forge nodes files trash purge <node-name> --id <trash-id>` deletes one trash
entry for good; without `--id` it empties the trash and asks you to type the
node name.

:::caution
Containers have no trash: deleting there is permanent. Changes inside a
container are lost when the container is recreated.
:::

## Select several items

- Tick the boxes at the start of the rows, or click a row and use
  <kbd>Ctrl</kbd>/<kbd>Cmd</kbd>+click to add rows and <kbd>Shift</kbd>+click
  to select a range. <kbd>Ctrl</kbd>+<kbd>A</kbd> selects everything in the
  folder.
- The selection bar shows how many items and how much data you selected, and
  offers **Download**, **Copy to…**, **Move to…**, **Compress…**,
  **Permissions…**, **Move to trash** and **Delete permanently**. Right-click
  a selected row to get the same actions for the whole selection.
- Several items download as one `.zip`. When some items fail, Forge lists
  each failure and keeps the rest.

From the CLI, `bulk` runs one action on many entries and reports each one.
`trash` and `delete` ask you to type the node name:

```sh
forge nodes files bulk <node-name> copy /srv/app/a.txt /srv/app/b.txt --to /srv/backup
forge nodes files bulk <node-name> trash /srv/app/tmp1 /srv/app/tmp2
```

```text
OK   PATH           ERROR
yes  /srv/app/tmp1  -
no   /srv/app/tmp2  <why this entry failed>
```

The command exits with `1` and prints `1 of 2 entries failed` when any entry failed; the others are done.

## Compress and extract

1. Select the files and folders, then **Compress…** (or **⋯** → **Compress…**
   on one row).
2. Enter the **Archive name** without the extension. The extension of the
   chosen format is shown after the field, and the line below it shows the
   full path the archive gets.
3. Choose the **Format** and select **Compress**, or press <kbd>Enter</kbd>.

   | Node | Formats |
   | --- | --- |
   | Linux | `.tar.gz` (default, smaller, keeps permissions and owners) or `.zip` (opens anywhere) |
   | Windows | `.zip` only; `.tar.gz` is shown disabled |

   **Compress** stays disabled while the name is empty, contains `/`, `\`,
   `< > : " | ? *` or control characters, or matches a file already in the
   folder. The archive is created in the current folder with mode `0644` and
   the folder's owner, like any new file.
4. To unpack, select **⋯** → **Extract…** on an archive, choose a new folder
   and select **Extract**.

```sh
# Pack two folders into a new archive on the node; the format follows the name
forge nodes files compress <node-name> /srv/backup/site.tar.gz /srv/app/public /srv/app/config

# Unpack into a new folder
forge nodes files extract <node-name> /srv/app/release.tar.gz /srv/app/release-2

# Replace a live folder at once (needs file.delete too)
forge nodes files extract <node-name> /srv/app/release.tar.gz /srv/app/public --replace
```

With `--replace`, Forge unpacks next to the folder and swaps the new files
in at once, so a live site never serves a half-unpacked folder. See
[Archives](/docs/concepts/file-explorer/#archives).

Forge refuses archives that try to write outside the folder or expand far
beyond their size, and skips links and device files in them.

## Change permissions and owners (Linux)

1. Select the items, then **Permissions…** (or **⋯** → **Permissions…**).
2. Tick the read, write and run boxes, or type an octal mode such as `0644`.
   Enter an owner and group to change them.
3. Tick **Apply to everything inside folders too** for a whole tree.
4. Select **Preview** to see how many entries change, then **Apply**.
   Preview first: a recursive change on the wrong folder is hard to undo.

```sh
# Count what would change, then apply
forge -o json nodes files chmod <node-name> 0644 /srv/app/public -R --dry-run | jq '.result | {changed, unchanged}'
forge nodes files chmod <node-name> 0644 /srv/app/public -R

# Owner and group
forge nodes files chown <node-name> www-data:www-data /srv/app/public -R
```

This needs `file.admin` (**Admin** or **Platform admin**) and an MFA check.
On Windows, **Permissions** shows the ACL read-only
(`forge nodes files acl <node-name> <path>`). On a root on a native app's
folder ([app root](/docs/concepts/file-explorer/#app-roots)), files belong
to the app's account: **Owner** is refused, and setuid and setgid bits are
removed from the mode.

## Search

1. Open the folder to search in and select **Search**.
2. Enter a file name pattern such as `*.conf`, text to find, or both.
3. Choose **Regular expression**, **Match case** or **Whole word** as
   needed, and adjust **Exclude**.
4. Select **Search**. Select a result to open the file.

If the result says **stopped at a limit** or **stopped after 50 s**, select
**Continue** to search further.

```sh
forge -o json nodes files search <node-name> /etc --name '*.conf' --content listen \
  | jq -r '.result.status, (.result.files[].path)'
```

```text
complete
nginx/nginx.conf
```

`status` is `complete`, `truncated` or `timeout`; paths are relative to the
folder you searched. One search runs at a time per person on each node.

## Verify

- The list shows the change after it completes.
- **Observe → Audit log** shows an event such as `file.upload`, `file.move` or
  `file.delete` with the path.
- `forge nodes files stat <node-name> <path>` shows the new size and a new
  `version`.

## Common mistakes

- **Saving without `--if-version`.** Without it `save` refuses an existing
  file. Read the version with `stat` first; do not delete the file to get
  around the check.
- **Expecting `--yes` to confirm a delete.** It is accepted and ignored. In
  CI, deletes fail with `confirmation_needs_terminal`; use the console or a
  terminal.
- **Deleting in a container root and expecting the trash.** Containers have
  no trash.
- **Extracting over a live folder without `--replace`.** Extract only
  creates new folders. Use `--replace` for an atomic swap.
- **Changing permissions recursively without a preview.** Use **Preview** or
  `--dry-run` first.
- **Uploading a file that already exists.** Uploads never overwrite unless
  you pass `--overwrite`; in the console, move the old file away first.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| The code prompt appears on every change | Your MFA check expired | Enter a code; it stays valid for a while |
| The CLI exits with `5` | The change needs an MFA-verified session and there is no terminal to ask on | Run `forge auth step-up`, then the command |
| `this root is read-only` | The root was approved read-only | Ask an administrator to approve it read-write |
| `source changed`, a merge view on save, or the CLI exits with `7` | The file changed on the node after you read it | Merge and save, or read the new version with `stat` and save again |
| `the destination already exists` | Copy, move or upload would replace a file | Choose another name, tick **Replace**, or pass `--overwrite` |
| `another change to this path is in progress` | Someone is saving or moving the same path | Try again in a moment |
| `the original folder no longer exists` | Restore needs the parent folder | Create the folder, then restore |
| `protected path (it contains protected files: …)` on move or delete | The folder holds, or could hold, a protected path (such as `/home/<user>` with `.ssh`) | Move or delete its other contents one by one; see [protected paths](/docs/concepts/file-explorer/#protected-paths) |
| `cancelled: the text did not match …; nothing was deleted` | What you typed at the delete prompt differs from the path | Run the command again and type the path exactly as you gave it |
| `confirmation_needs_terminal` | A delete ran without a terminal, or with `--non-interactive` | Run it in a terminal, or delete in the console |
| A replaced program lost its setuid or setgid bit | New content never inherits setuid/setgid | An administrator sets the bits again under **Permissions** (`file.admin`) |
| `that archive is gone` on download | The archive expired, was downloaded already, or was made by someone else or through another root | Make the archive again |
| `8.3 short names are not accepted` (Windows) | The path uses a short name such as `PROGRA~3` | Use the long name |
| `too large to copy at once` | Copies are limited to 10,000 entries or 1 GiB | Copy smaller parts |
| `the disk is full` | No space on the node | Free space, then retry; uploads resume |
| `the node is busy with other searches` | Two searches are already running on the node | Try again when they finish |
| `files in an app's folder belong to the app's account; changing the owner is not allowed` | You set **Owner** on an [app root](/docs/concepts/file-explorer/#app-roots) | Leave **Owner** empty. To change an owner anyway, use the whole-node root (`file.node`) |
| `` `.forge` holds the app's launcher, which Forge manages; it cannot be changed here `` | The path is the app's `.forge` folder or inside it | Change the app's command or settings in the service instead; see [Services](/docs/guides/services/) |
| `the app's folder itself cannot be moved or removed here` | You moved or deleted the root's top folder | Move or delete its contents instead, or remove the app |
| `permission denied on …` in an app root | The file is owned by root, typically created by an older Forge, and the app's account cannot change it | Change its owner on the node, for example `sudo chown <environment>-<app>:<environment>-<app> <path>`, or from the whole-node root. Never change `.forge` |
| `<environment>/<app> has no account on this node yet; deploy the app first` | The app is not deployed on this node, or its account was removed | Deploy the app to the node again |
| `/var/lib/forge-app-store/<environment>/<app> is not the app's own folder; remove it and try again` | Something other than the app's own folder sits at the app's trash and revision store | Inspect it, remove it on the node, and retry; Forge creates the store again |
| `the operation did not finish within 120 s` (600 s for a search) | An operation on an app root ran too long | Work on smaller parts, or narrow the search |

## Next steps

- [File explorer](/docs/concepts/file-explorer/): checks, limits and retention.
- [Browse files on a node](/docs/guides/browse-files/)
- [Give temporary SFTP access](/docs/guides/sftp-access/) for large transfers.
- [`forge nodes files`](/docs/reference/cli/nodes-files/): every command and flag.
- [REST API: Files](/docs/reference/rest-api/#files)
