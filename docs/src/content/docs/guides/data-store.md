---
title: Check and clear the data store
description: See how large Forge's own database is and what fills it, delete old jobs, deployments, alarms and events, and give the room back to the disk.
sidebar:
  order: 3.4
---

This guide shows what Forge's main database holds, how to delete old history
from it, and how to make the file smaller. It covers the database Forge itself
runs on, SQLite or PostgreSQL. Logs and metrics are in the
[analytics store](/docs/guides/databases/), which has its own page under
**Settings → Analytics**.

## Before you begin

- To see the figures you need `view` on the platform, which every
  platform-scope role has.
- To clear or compact you need `system.update` on the platform (the
  **Platform admin** role) and an MFA-verified session, unless MFA is turned
  off for the server.
- Clearing cannot be undone. Take a backup first if you might need the entries
  again.

## See what the database holds

Open **Admin → Settings** and select the **Data store** tab. The page shows the
engine and its version, the size, the number of rows, and for SQLite the write-ahead
log and the free room inside the file. **What it holds** groups the tables:

| Data | Kept | Can be cleared |
| --- | --- | --- |
| **Jobs** | Until cleared | Finished jobs older than 7 days or more |
| **Deployments** | Until cleared | Finished deployments older than 7 days or more |
| **Alarms** | Until cleared | Alarms that are over, from 7 days ago or longer |
| **Notifications** | 30 days | Settled messages older than 7 days or more |
| **Live events** | 14 days | Events older than 1 day or more |
| **Health history** | 7 days | Values older than 1 day or more |
| **Terminal commands** | `[audit] command_days`, 180 days by default | No |
| **Audit log** | Always | No |
| **Configuration** | In use | No |

**Kept** is the age at which Forge deletes entries by itself. **Tables** lists
every table with its rows and size. On PostgreSQL the row counts are the
engine's estimates.

## Clear old history

1. Click **Clear…** next to the data.
2. Under **Delete what is older than**, select an age. The dialog counts what
   would go.
3. Click **Delete**.

What is still needed stays, however old it is:

| Data | Stays |
| --- | --- |
| **Jobs** | Queued and running jobs, the last job of each service, stack and package, and jobs that a kept deployment or a [privileged approval](/docs/guides/services/) refers to |
| **Deployments** | Unfinished ones, and the 10 newest and the last successful one of each service. Releases are not touched, so rolling back still works |
| **Alarms** | Firing ones, and those with a message still to send |
| **Notifications** | Messages waiting to be sent or held back by a silence |
| **Health history** | The current values |

One request deletes at most 50,000 entries. When more are left, the message
says so: clear again.

:::note
Alert statistics and the **Jobs** and **Deployments** pages no longer show what
you delete. The audit log still has the record of every change.
:::

## Make the SQLite file smaller

SQLite keeps the room of deleted entries inside its file and fills it with new
data, so the file does not shrink by itself. To give the room back to the disk,
click **Compact…** and confirm. Changes in Forge wait until it is done, usually
a few seconds. The disk needs room for two more copies of the data meanwhile.

While Forge runs, this works for up to 200 MiB of data. For a larger database,
stop Forge and compact on the server:

```sh
sudo systemctl stop forge-server
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml db compact
sudo systemctl start forge-server
```

PostgreSQL reuses the room by itself, so there is nothing to compact.

## Verify

**Size** and **Free room** show the new figures. The
[audit log](/docs/concepts/audit/) has `server.datastore.clear` with what was
deleted and how much, and `server.datastore.compact` with the size before and
after.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Compact…** is unavailable | Less than 1 MiB is free, or the database is too large to compact while Forge runs | Nothing to do, or stop Forge and run `forge-server db compact` |
| "the data store is being cleared or compacted" | Somebody else started it | Wait until that is done |
| `db compact` answers "is Forge stopped?" | The database is in use, or the disk is full | Stop the `forge-server` service and check the free disk space |
| The file is as large as before after clearing | SQLite keeps the room for new data | Compact it |

## Next steps

- [Databases](/docs/guides/databases/)
- [REST API: data store](/docs/reference/rest-api/#data-store)
