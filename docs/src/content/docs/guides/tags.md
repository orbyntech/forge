---
title: Tag nodes, clusters, environments and services
description: Add free-text or key:value tags to nodes, clusters, environments and services in the console or with the forge CLI, and filter the node list by tag.
sidebar:
  order: 20
---

Use tags to label parts of your fleet, for example `active`, `standby`,
`dc:fra1` or `location:karachi`, and to filter the node list by those
labels. This guide shows how to set them in the console and with the
[`forge` CLI](/docs/reference/cli/), and how to filter by them.

Tags are labels for people and filters. They do not grant access. One tag
key has a meaning in the console: a node's `group:<name>` tag puts it in a
node group on the cluster pages (see [step 2](#2-put-nodes-in-node-groups)).

## Before you begin

Reading tags needs `view` on the item. Changing them needs the right that
manages the item:

| Item | Cedar action to change tags | Roles that have it |
| --- | --- | --- |
| Node | `server.manage` on the node | **Platform admin**, **Admin**, **Operator** |
| Cluster | `workspace.manage` on the cluster | **Platform admin**, **Admin** |
| Environment | `workspace.manage` on the environment | **Platform admin**, **Admin** |
| Service | `deploy` on the service's environment | **Platform admin**, **Admin**, **Operator**, **Developer** |

Tags follow these rules. Forge checks them on the server, so the console,
the CLI and the API behave the same:

- A tag is a plain word (`standby`) or `key:value` (`dc:fra1`). Both sides
  of `key:value` must be non-empty.
- At most 64 characters per tag and 50 tags per item.
- No commas and no control characters.
- Spaces around a tag and around the `:` are trimmed, so ` dc : fra1 `
  becomes `dc:fra1`.
- Duplicates are dropped ignoring case (`ACTIVE` and `active` are one tag).
  The first spelling wins.
- The set is stored sorted, ignoring case.

## Steps

### 1. Tag a node

In the console:

1. Open **Nodes** and select the node.
2. On the **Overview** tab, find the **System** card and its **Labels**
   row.
3. Type a tag in the field (it reads **Add a tag, e.g. dc:fra1** while
   the node has none) and press <kbd>Enter</kbd> or a comma. Forge saves at
   once; there is no separate save button. While you type, tags already used
   on other nodes are suggested, which keeps spellings consistent.
4. To remove a tag, select **×** on it.

Without the right to change tags, the row shows the tags read-only, or
**No tags**.

![A node's System card with the Labels row showing the active and dc:fra1 tags and the Add tag field](../../../assets/screenshots/tags-node-labels.webp)

With the CLI, `forge nodes tags` takes the node's id, hostname or display
name. Without a flag it lists the tags:

```sh
forge nodes tags lab-a
forge nodes tags lab-a --add dc:fra1,active
forge nodes tags lab-a --remove standby
forge nodes tags lab-a --set dc:fra1,active
forge nodes tags lab-a --set ""
```

Each command prints the node's tags after the change:

```text
tags  active, dc:fra1
```

- `--add` and `--remove` take a comma-separated list and change only those
  tags. `--remove` matches the tag exactly, including case.
- `--set` replaces the whole set; `--set ""` clears it. It cannot be
  combined with `--add` or `--remove`.

### 2. Put nodes in node groups

Forge has no separate node-group objects. A node's group is its first
`group:<name>` tag. The cluster pages group nodes by it, and nodes without
one share one set (**Ungrouped** when other groups exist). The node's **System** card shows the group
in its **Group** row.

```sh
forge nodes tags lab-a --add group:web
forge nodes tags lab-b --add group:web
forge nodes tags lab-c --add group:db
```

### 3. Tag a cluster

Open **Infrastructure → Clusters**, select the cluster and open its
**Settings** tab. Use the **Tags** row as for a node.

### 4. Tag an environment

Open **Projects**, select the project and the environment, and open the
environment's **Settings** tab. The **Environment** card has a **Tags**
row.

### 5. Tag a service

Open the service from **Services** and select its **Settings** tab. Use the
**Tags** section.

### Clusters, environments and services from the CLI

There is no typed CLI command for these kinds; use
[`forge api request`](/docs/reference/cli/api/#forge-api-request) with
the tags API. `PUT` replaces the whole set, so read it first when you want
to add one tag:

```sh
forge api request GET /api/v1/tags/cluster/<cluster-id>
echo '{"tags": ["dc:fra1", "tier:edge"]}' \
  | forge api request PUT /api/v1/tags/cluster/<cluster-id> --body @- --yes
```

The kinds are `server`, `cluster`, `environment` and `service`. The answer
is the stored set, `{"tags": [...]}`.

### 6. Filter nodes by tag

In the console, open **Nodes** and pick a tag in the **Tag** filter. Each
entry shows how many nodes carry it, for example `dc:fra1 (3)`; pick
**All tags** to clear it. The search box also matches tag text. The filter
is kept in the URL, so you can share the link. To require several tags,
list them in the URL, comma-separated: a node must carry every one.

```text
/nodes?tag=dc:fra1,active
```

With the CLI, call the node list with the tags. Repeat `tag`, or give a
comma-separated list; both mean the same, and matching ignores case:

```sh
forge api request GET '/api/v1/servers?tag=dc:fra1&tag=active'
```

`forge nodes list` has no tag filter, but its JSON carries each node's
tags, so `jq` works too.

## Verify

- The tag appears on the item, and in the **Tag** filter on **Nodes** with
  a count.
- `forge nodes tags <node-name>`, or
  `forge api request GET /api/v1/tags/<kind>/<id>`, lists it.
- **Observe → Audit log** shows a `tags.update` event with the old set
  (`from`) and the new set (`to`).

## Common mistakes

- **Typing a comma inside a tag.** The console and `--add` split on
  commas, so `dc:fra1,rack2` becomes two tags.
- **Using `PUT` to add one tag.** It replaces the set; the other tags are
  removed. Read the set first, or use `forge nodes tags --add` for nodes.
- **Expecting tags to limit access.** They are labels; use
  [access profiles](/docs/guides/access-profiles/) to limit access.
- **Two spellings for one idea** (`dc:fra1` and `datacenter:fra1`). Pick a
  key once; the suggestions in the console help.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| No **Add tag** field; the row shows tags read-only or **No tags** | You have `view` but not the manage right | Ask for a role from the table above |
| An error toast after you add a tag on a cluster, environment or service | You lack the manage right for that kind | Ask for a role from the table above |
| `400` "tag `…`: use `key:value` with both parts, or a plain word" | A tag like `dc:` or `:fra1` | Fill both sides or drop the colon |
| `400` "tag `…` contains a control character or a comma" | A comma in the tag (API) | Split it into two tags |
| `400` "tag `…` is longer than 64 characters" | The tag is too long | Shorten it |
| `400` "at most 50 tags per item" | Too many tags | Remove tags you no longer need |
| `--remove` left the tag in place | The case differs (`Active` vs `active`) | Use the exact spelling `forge nodes tags <node>` prints |

## Next steps

- [Node overview, storage and connectivity](/docs/guides/node-monitoring/)
- [Working inside a cluster](/docs/guides/clusters/)
- [REST API: Tags](/docs/reference/rest-api/#tags)
