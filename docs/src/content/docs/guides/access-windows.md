---
title: Limit access to certain hours
description: Give somebody access only in a maintenance window, and know what happens to shells and commands when it closes.
sidebar:
  order: 31
---

An **access window** makes an access profile grant something only at certain
hours, such as every night from 00:00 to 03:00. Outside of the window the
assignment grants nothing at all: no terminal, no deploy and no API call.

## Before you begin

- You need `user.manage` on the scope and an MFA-verified session, as for every
  [assignment](/docs/guides/access-profiles/).
- Know the time zone the hours are meant in. A window always names one, so it
  never depends on where the server runs.

## Add a window

1. Check what the person has already. A window does not take anything away:
   somebody who also has a role or an assignment without a window keeps that
   access around the clock.

   ```sh
   forge access effective ann server:<node-id> --allowed
   ```

2. Assign the profile with a window:

   ```sh
   forge access assignments add ann Operator server:<node-id> \
     --window 00:00-03:00 --window-name "Night maintenance" --zone Europe/Amsterdam
   ```

3. Limit it further if you need to:

   | Option | What it does |
   | --- | --- |
   | `--days mon-fri` | Opens only on these days. A window that passes midnight belongs to the day it opens on |
   | `--first-day`, `--last-day` | Opens only between these days, for work that happens once |
   | `--finish-minutes 0` | Ends a running command at once when the window closes |
   | `--reason-required` | Asks for a reason for every shell and command |
   | `--skip-approval` | [Rules](/docs/guides/command-rules/) that ask for an approval do not hold in the window. Needs `remote.rules` on the scope |

## What happens when it closes

| What is open | What happens |
| --- | --- |
| A shell on a node or in a container | It is told 10 minutes and 1 minute before, and closes with the window |
| A single command (`forge nodes exec`) | It may finish for 15 minutes, or for the number of minutes the window says |
| Everything else | The next request is refused |

The refusal names the window and when it opens next. Access that is taken away,
rather than ending with a window, ends within 30 seconds and leaves no minutes to
finish.

When the clocks change, the window keeps its hours on the clock: it is an hour
shorter or longer that night.

## Ask for more time

Work that runs late does not need a new assignment. Ask for more time while the
window is open, or within an hour after it closed:

```sh
forge nodes extend <node-name> --minutes 30 --reason "migration runs late"
```

Somebody with `remote.approve` on that node decides
(`forge nodes requests approve <request-id>`). You then have the same access
for that many minutes, counted from the approval, on that node only. It ends by
itself.

## Verify

Ask what the person may do at a time inside the window and at one outside of it:

```sh
forge access effective ann server:<node-id> --at 2027-01-31T01:00:00Z --allowed
forge access effective ann server:<node-id> --at 2027-01-31T12:00:00Z --allowed
```

The person sees their own hours with `forge nodes access`.

## Remove it

Remove the assignment. To change a window, add the new assignment first and then
remove the old one.

```sh
forge access assignments list
forge access assignments remove <assignment-id>
```
