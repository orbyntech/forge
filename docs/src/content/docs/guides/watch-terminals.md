---
title: See and watch terminal commands
description: Read which terminals people opened and which commands they ran, and get an alert when one matches your conditions.
sidebar:
  order: 4
---

Forge records every terminal that is opened through it and the commands that
run in it, on every environment. This guide shows how to read that record and
how to get an alert when a terminal or a command matches your conditions.

Commands are recorded, not blocked.

## Before you begin

- Reading everyone's terminals needs `remote.history` on the workspace
  (**Auditor**, **Admin** or **Platform admin**). Everyone can read their
  own with the CLI (`--mine`).
- Alert rules need `alert.manage` on the workspace.
- Nodes need Linux and an up-to-date agent. See
  [What is not recorded](#what-is-not-recorded).

## Read the record

1. Open **Observe → Audit log**.
2. Select **Commands** to see what was run in terminals, **Sent commands** for
   `forge nodes exec` and how each one ended, or **Terminals** to see who opened
   a terminal, where, and for how long.
3. Narrow the list by person, node, environment, time or text. Under
   **Terminals**, turn on **Only with a recording** to see what you can
   [watch](#watch-a-recording).

Commands that a script or another command started are hidden. Turn on
**Include commands started by scripts** to see what a script did.

With the CLI:

```sh
forge sessions history --since 7d
forge sessions commands --node <node-name> --search "systemctl"
forge sessions commands --mine
```

Commands sent with `forge nodes exec` are kept as they were sent, with the
address they came from, the exit status and the amount of data each way. An
exec started through a node's
[Docker API](/docs/concepts/docker-engine-api/) is listed the same way, as a
container session of the client `docker`.

```sh
forge nodes exec-history --node <node-name> --failed
forge nodes exec-history --search "systemctl restart" --since 30d
```

### In the node's own log

The node's `sshd` also names the person at each login, even when several people
share an account:

```sh
journalctl -u ssh | grep 'ID forge:'
```

```text
Accepted publickey for deploy from 192.0.2.10 … ID forge:user:<user-id>:<node-id>:ann:<session-id> … CA ED25519 …
```

The last part is the session id that `forge sessions history` shows. The
service is called `sshd` on some systems.

## Watch a recording

Forge records what a shell shows on nodes where something of a
[protected environment](/docs/guides/project-explorer/) runs, even when the
node itself has no environment. In a Swarm cluster that is every node. A
recorded shell starts with **This session is recorded**. Recordings are for
shells on a node and in a container, and for `forge nodes exec --tty`.

Watching one needs `remote.replay` on the workspace (**Admin** or **Platform
admin**) and an [MFA-verified session](/docs/guides/mfa/), because a recording
can show secrets. Everyone who watches or downloads one is in the audit log
(`terminal.replay`).

```sh
# Sessions that have one; the RECORDING column shows its size
forge sessions history --node <node-name> --with-recording

# Play it, twice as fast
forge sessions replay <session-id> --speed 2

# Or read it as text, without playing it
forge sessions replay <session-id> --text

# Or save it for asciinema and other players
forge sessions replay <session-id> --file session.cast
```

In the console, **Watch** opens the recording. **Play** shows it as a terminal
and **Text** shows everything at once, to scroll, search and copy. Every session
plays at the same pace, about three lines a second, so that a short one does not
rush by. Turn on **Real timing** to see it as fast as it happened, with every
pause.

- **What is typed is never recorded**, only what the screen shows. A password
  typed at a hidden prompt is therefore not in it. Anything the shell prints
  is, such as a secret in a file that somebody reads or in a command line that
  the shell echoes.
- A recording is text with times, not a video. It is packed and encrypted on
  the Forge server, and deleted after 30 days. It holds at most 20 MB of output
  per shell.
- All recordings together take at most 10 GB. When that is used up, Forge
  deletes the oldest ones before their time, within five minutes. The audit log
  says how many (`terminal.recordings.removed`). The limit counts the packed
  files; the size next to a recording is that of its text, which is larger.
- The output of a single command is kept only when a
  [command rule](/docs/guides/command-rules/#keep-the-output-of-a-command) says
  so.

### Choose what is recorded

```sh
# Show the setting, and the space recordings take
forge sessions recordings

# Every shell on every node, for 60 days
forge sessions recordings --record everywhere --keep-days 60

# Room for 50 GB of recordings
forge sessions recordings --max-gb 50

# No recording, no shell
forge sessions recordings --required true
```

Changing it needs `remote.rules` (**Admin** or **Platform admin**) and MFA. It
holds for shells that open from then on; only the limit on space holds at once.
Update the CLI first: 0.1.6 can show the setting but not change it on a newer
server.

When a recording cannot be written or reaches its limit, the shell goes on and
an alarm **Session not recorded** (`terminal.unrecorded`) says so. With
`--required true` the shell is refused, or ended, with `not_recorded` instead.

A terminal through a node's [Docker API](/docs/concepts/docker-engine-api/),
such as `docker exec -it`, is recorded too. A Docker client cannot show the
line that says so, and the recording has a fixed size of 120 by 40 characters.

## Get an alert

1. Open **Observe → Alerts → Rules** and select **New rule**.
2. Pick a template, or pick one of these subjects:

   | Subject | Fires when |
   | --- | --- |
   | **Terminal opened** (`terminal.open`) | Somebody opens a terminal |
   | **Command run in a terminal** (`terminal.command`) | Somebody runs a command that matches |
   | **Approval needed** (`terminal.request`) | A [rule](/docs/guides/command-rules/) holds a command or shell until somebody approves it |
   | **Break-glass used** (`terminal.break_glass`) | Somebody went past an approval in an emergency |
   | **Session not recorded** (`terminal.unrecorded`) | A shell that should be [recorded](#watch-a-recording) is not |

3. Add conditions. **All** of them must hold. Each one compares a field with a
   regular expression:

   | Field | What it holds |
   | --- | --- |
   | `command` | The command line, with secrets masked |
   | `account` | The account the command ran as, such as `root` after `sudo` |
   | `person` | Who opened the terminal |
   | `login` | The account they signed in to the node as |
   | `node` | The node's name |
   | `environment` | The container's environment. For a node: any environment that runs on it |
   | `service` | The service or stack the container belongs to |
   | `container` | The container's name |
   | `kind` | `terminal`, `container` or `exec` |

4. For a command rule, select **Try it** to see which recent commands it would
   have matched, on every node. This needs `remote.history`.
5. Select **Save**. To be told about alarms, set up a
   [notification policy](/docs/guides/alarm-notifications/).

One terminal opens one alarm per rule. Later matches are added to that alarm's
timeline. A `terminal.open` alarm resolves when the terminal closes, and a
`terminal.command` alarm when nothing matched for 15 minutes (you can change
that).

An alarm says who and where, but not the command, because messages leave Forge
and a command can hold a secret. Turn on **Show the command in the alert** to
include it.

### Write a pattern

- A pattern matches anywhere in the text. Use `^` and `$` for the whole of it:
  `^shop-prod$`.
- Upper and lower case differ. Start with `(?i)` to ignore case.
- `\b` is a word boundary: `\brm\b` matches `rm`, not `farm`.
- There is no look-ahead and there are no back-references. For "but not", add
  a second condition with **does not match**.

For example, a rule for `docker` commands in production by anyone but the
`deploy` login, as the CLI takes it (`forge alerts create-rule @rule.json`):

```json
{
  "name": "Docker by hand in production",
  "severity": "major",
  "scope": { "kind": "servers" },
  "subject": "terminal.command",
  "spec": {
    "conditions": [
      { "field": "command", "op": "matches", "pattern": "\\bdocker\\b" },
      { "field": "environment", "op": "matches", "pattern": "^production$" },
      { "field": "login", "op": "not_matches", "pattern": "^deploy$" }
    ]
  }
}
```

## What is not recorded

The record shows what people do in ordinary work. It is not a barrier against
somebody who wants to hide what they do.

| Not recorded | Why |
| --- | --- |
| Shell built-ins such as `cd`, `export` and `echo` | They start no program. Each command carries the folder it ran in |
| Commands that do not exist on the node | Nothing runs |
| What is typed inside a program, such as SQL in `psql` or edits in `vim` | Only the program's command line is seen |
| Output | Only in a [recording](#watch-a-recording) |
| Windows nodes, and nodes with an older agent | The terminal is listed as not recorded |
| A container shell opened with `login=` | It runs over SSH through `sudo docker exec`; the `docker exec` line is recorded, commands in the container are not |
| Work handed to another service, such as `systemd-run`, `cron` or `at` | It does not run in the terminal |
| Terminals that were open while the agent was updated | The new agent does not know them |
| SSH sessions opened without Forge | They have no Forge session |

Alerts on commands arrive within the same 30 seconds as the record.
Somebody with root on the node can stop the agent or its recording.

A terminal records at most 600 typed and 120 started commands a minute. A
command that ends within milliseconds can also be gone before the node reads
it. The next recorded command says how many were left out; after the last one,
an entry without a command says so. A command is cut after 4,000 characters.

:::caution[Commands can hold secrets]
The node masks values that look like passwords, tokens and keys before it sends
a command. It cannot know every form. Pass secrets on stdin or in a file, never
as an argument.
:::

Terminals and commands are kept for 180 days. Change it with
[`audit.command_days`](/docs/reference/configuration/#audit-log).

## Verify

1. Open a terminal on a node. The terminal says that commands are recorded.
2. Run `ls /tmp`.
3. The command appears under **Observe → Audit log → Commands** within 30
   seconds: the node sends commands with its next heartbeat.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| A terminal is listed as not recorded | The node runs Windows, or its agent is older | Update the agent under **Admin → Updates → Agents** |
| The agent is up to date and nothing is recorded | The agent's helper could not follow the node's processes, for example because it runs in a container | Read `journalctl -u forge-agent-helper` on the node |
| An environment condition fires for another environment | Several environments run on the node, or the container belongs to no service | Add a condition on `service` or `container` |
| `400` "is not a valid regular expression" | The pattern has a mistake, or uses look-ahead | See [Write a pattern](#write-a-pattern) |

## Next steps

- [Browser terminal (SSH)](/docs/guides/terminal/)
- [Search the audit log](/docs/guides/search-audit-log/)
- [Alert rule templates](/docs/reference/alert-rule-templates/#terminal-templates)
- [`forge sessions`](/docs/reference/cli/sessions/)
