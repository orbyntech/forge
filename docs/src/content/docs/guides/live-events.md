---
title: Follow live events
description: Watch deploys, health changes, container exits, alerts and node changes as they happen, and find the reason of a failure.
sidebar:
  order: 22
---

The **Live events** panel shows what happens in Forge, one line per event, at
the bottom of every page.

## Before you begin

- You are signed in to the console. You see an event only when you may view
  everything it names, so somebody with access to one environment sees only
  that environment's events.
- Update the agents to see container exits. Older agents do not report them.

## Steps

1. **Open the panel** with the events button in the top bar. While it is
   closed, the button counts new failures and warnings.

2. **Read a line.** It shows the server's time, what happened, where, and who
   did it. A job is one line from start to result:

   ```text
   Deploy shop   staging · lab-a   Running: health check
   Deploy shop   staging · lab-a   Succeeded in 42 s · ci
   ```

   A failure is red and gives the failed step and the reason.

3. **Go further.** Select a job's line to open the job. Select a service or
   node name to open its page. Open a line's details for its times and id.

4. **Narrow the list** by text, environment, node, type or severity.

5. **Show background checks** when you need the routine reads that Forge makes
   on its own, such as reading the state of an ingress. They are hidden unless
   they fail.

6. **Clear** hides everything up to now in this browser. It deletes nothing.

## What appears

| Type | Events |
| --- | --- |
| Jobs | Deploys, restarts, package installs, site changes and every other job |
| Health | A check starts failing or passes again |
| Containers | A container ends without being asked to: exit code, out of memory, restarted. Repeats within an hour are counted on one line |
| Alerts | An alert fires or resolves |
| Releases | A deploy webhook or watched tag delivers a new image |
| Certificates | Renewed, failed to renew, uploaded or deleted |
| Configuration | Services, stacks, environments, sites, settings, webhooks, registries and alert rules are created, changed or deleted |
| Updates | A newer version of an installed package is available |
| Terminals | Somebody opens a terminal on a node or a shell in a container. Commands are not shown |
| Nodes | A node goes offline, comes back or is drained |

The panel never shows a job's payload or output, because both can hold
secrets. Events are kept for 14 days and background checks for one day. The
[audit log](/docs/guides/search-audit-log/) is the lasting record.

## Related

- [Health checks](/docs/guides/health-checks/)
- [Alerts](/docs/guides/alerts/)
- [Live events in the API](/docs/reference/rest-api/#live-events)
