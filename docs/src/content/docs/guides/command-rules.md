---
title: Ask before a command runs
description: Set rules that ask for a reason or somebody's approval before a command or shell starts on a node, or that block it.
sidebar:
  order: 32
---

A **rule** looks at a command or a shell before it starts on a node and says
one of four things: allow it, ask for a reason, ask somebody else to approve
it, or block it. Forge has no rules until you add some, so nothing changes
until then.

Rules hold for `forge nodes terminal`, `forge nodes exec`, terminals in the
console, container shells, and commands through the
[Docker Engine API](/docs/guides/docker-engine-api/).

:::caution
A rule reads the text of a command. It stops mistakes and makes people think
twice; it is not a wall against somebody who wants to get past it. A script on
the node, or a shell that was allowed, can run anything. What keeps people out
is [who may connect, and with which account](/docs/guides/node-access/).
:::

## Before you begin

- Adding and changing rules needs `remote.rules` (**Admin** or **Platform
  admin**) and an [MFA-verified session](/docs/guides/mfa/) when the server
  requires MFA.
- Approving needs `remote.approve` on the node. Make sure that at least two
  people have it: nobody can approve their own request.
- Mark the environments that need more care as
  [protected](/docs/guides/project-explorer/); a rule can be for those only.

A rule for an environment, or for protected ones, holds on every node where
something of it runs, also when the node itself has no environment. On a node
that several environments share, asking and blocking count as soon as one of
them has such a rule; a rule that allows a command counts only when it covers
all of them. In a Swarm cluster every node counts as running everything of the
cluster.

## Start with the examples

1. Add the example rules. They are switched off:

   ```sh
   forge nodes exec-rules add-examples
   ```

2. Try a few commands you use, as if all of them were on. Nothing runs:

   ```sh
   forge nodes exec-rules test <node-name> --login deploy --all-rules -- systemctl restart nginx
   ```

3. Switch on the ones you want:

   ```sh
   forge nodes exec-rules enable "Restart or stop a service"
   ```

4. Add your own:

   ```sh
   # Two approvals before anything is deleted from a database, in protected environments
   forge nodes exec-rules add "Drop a database" --result approve --approvers 2 \
     --program dropdb --protected

   # No shell as root outside office hours
   forge nodes exec-rules add "Root shell at night" --result block --shells \
     --privileged-accounts --hours 18:00-08:00 --zone Europe/Amsterdam
   ```

## How a rule is decided

- The **strictest** rule that matches counts, in any order: block, then
  approve, then reason, then allow.
- With several rules that ask for approvals, each one must be met.
- Forge finds programs behind `sudo`, `env`, `nohup` and the like, and in
  every part of a pipe or a list. A rule for an account also matches the
  account that `sudo` changes to.
- What Forge cannot be sure of, such as `sh -c`, `eval`, `$(…)` or a script by
  path, counts as **unknown**. Only a rule with that exact command line can
  allow it, and the match `--unknown` is for everything that no other rule
  names.
- A command that no rule matches is allowed.

## Keep the output of a command

A rule can also keep what a matching command prints, for example a report that
an auditor asks for later:

```sh
forge nodes exec-rules add "Keep user reports" --result allow --program lastlog --keep-output
```

`forge nodes exec` then says that the output is kept, and
[`forge sessions replay`](/docs/reference/cli/sessions/#forge-sessions-replay)
shows it. At most 256 KB is kept, encrypted, for as long as
[recordings](/docs/guides/watch-terminals/#watch-a-recording). The output can
hold secrets: use it for commands that you know. It is not kept for a command
sent through the Docker API.

## When a command is held

The command waits, and people with `remote.approve` on that node get an
[alarm](/docs/guides/alerts/). The alert rule **Approval needed**
is added to your alert rules the first time, so you can choose who hears of it.

```text
$ forge nodes exec db-1 --reason "CHG-1042" -- systemctl restart postgresql
forge: This needs an approval by somebody else ("Restart or stop a service").
forge: waiting for an approval until 14:35: request 0190…. Ctrl+C stops waiting, not the request; …
```

Somebody else looks at it and decides, in the console or with:

```sh
forge nodes requests list --status pending
forge nodes requests approve <request-id>
```

An approval is for exactly one thing: this person, node, account, command and
piped input. It works **once**, within 10 minutes. Change one character and it
needs another one. The person's access and the rules are checked again before
the command starts.

A shell is approved for a time (`--minutes`, 60 by default) and closes when it
is over. With `--no-wait` the command asks and ends; run the same again once it
is approved.

The piped input is part of what is approved, so it has to end before the request
is made. In a script or CI job whose own input stays open, add `--no-stdin`.

Change the times with `forge nodes exec-rules times --answer-minutes 30 --use-minutes 10`.

## In an emergency

**Break-glass** goes past an approval, never past a block. No built-in role has
it: put `remote.break_glass` in an [access profile](/docs/guides/access-profiles/)
and give that to two people by name.

```sh
forge nodes exec db-1 --break-glass --reason "shop is down" -- systemctl restart postgresql
```

It raises a critical alarm, which stays open until somebody else reviews what
happened:

```sh
forge nodes break-glass list --open
forge nodes break-glass review <session> --note "restart was right"
```

:::tip
Keep one emergency account on every node that does not depend on Forge, with
its key in a safe, for the day the Forge server itself is down.
:::

## Together with access windows

- A window with `--reason-required` asks for a reason for everything in it.
- A window with `--skip-approval` sets approvals aside, because the work was
  planned. Blocks still hold.
- [More time](/docs/guides/access-windows/#ask-for-more-time) after a window is
  approved the same way.

## Verify

Send a command that a rule holds, without waiting:

```sh
forge nodes exec <node-name> --no-wait --reason test -- systemctl restart nginx
```

It exits with `5` and names the request. `forge nodes requests cancel` takes it
back.

## Troubleshooting

| Message | Cause | What to do |
| --- | --- | --- |
| `a rule blocks this` | A rule with the result `block` matched | `forge nodes exec-rules test` names it. Break-glass does not go past it |
| `this needs an approval …; update the Forge CLI` | The CLI is older than 0.1.6, or the command came through the Docker API | Update the CLI; use `forge nodes exec` instead of the Docker API |
| `the rules changed since this was approved` | Somebody changed a rule in between | Send the command again |
| `a command that needs an approval takes at most 10 MB of input` | The input is approved with the command | Upload the file first, then run the command on it |
| `rules for commands on nodes ask this group for approvals` | You are deleting a group that approves | Change these rules first |
