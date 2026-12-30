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

- You need the **Platform admin** role. Nobody else sees the page, and an
  access profile cannot grant it.
- To clear or compact you also need an MFA-verified session, unless MFA is
  turned off for the server.
- Clearing cannot be undone. Take a backup first if you might need the entries
  again.

## See what the database holds

Open **Admin → Settings** and select the **Data store** tab. The card at the
top shows the size of the database, its engine and version, and for SQLite the
write-ahead log. The bar splits the size by what fills it; the hatched part is
free room inside a SQLite file.

| Data | Kept | Can be cleared |
| --- | --- | --- |
| **Jobs** | Until cleared | Finished jobs |
| **Health history** | 7 days | Past values |
| **Deployments** | Until cleared | Finished deployments |
| **Live events** | 14 days | All |
| **Alarms** | Until cleared | Alarms that are over |
| **Notifications** | 30 days | Settled messages |
| **Audit log** | Always | No |
| **Terminal commands** | `[audit] command_days`, 180 days by default | No |
| **Configuration** | In use | No |

**Kept** is the age at which Forge deletes entries by itself. The list of
tables at the bottom of the page opens to every table with its rows and size.
On PostgreSQL the row counts are the engine's estimates.

## Clear old history

1. Under **Clean up old history**, select an age: 7, 30, 90 or 180 days, or 1
   year. Each line counts what is older and shows about how much room it takes.
2. Clear the checkbox of everything you want to keep.
3. Click **Delete old history…**, check the list, and click **Delete**.

What is still needed stays, however old it is:

| Data | Stays |
| --- | --- |
| **Jobs** | Queued and running jobs, the last job of each service, stack and package, and jobs that a kept deployment or the approval of a privileged service refers to |
| **Health history** | The current values |
| **Deployments** | Unfinished ones, and the 10 newest and the last successful one of each service. Releases are not touched, so rolling back still works |
| **Alarms** | Firing ones, and those with a message still to send |
| **Notifications** | Messages waiting to be sent or held back by a silence |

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

The size, the bar and **Free room** show the new figures. The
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
