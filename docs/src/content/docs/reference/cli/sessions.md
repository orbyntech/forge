---
title: forge sessions
description: The forge sessions commands that list open terminal and exec sessions, end one, and read which terminals were opened and what was run in them.
sidebar:
  order: 25
---

`forge sessions` lists the terminal and exec sessions that are open right
now, from the console and the CLI, and ends one on demand. It also reads the
record of past terminals and their commands. For how sessions
open and stay safe, see [Browser terminal (SSH)](/docs/guides/terminal/). Every
command takes the [global flags](/docs/reference/cli/#global-flags).

## Commands

| Command | What it does |
| --- | --- |
| [`forge sessions list`](#forge-sessions-list) | Lists your open sessions, or everyone's with `--all` |
| [`forge sessions history`](#forge-sessions-history) | Lists terminals that were opened |
| [`forge sessions commands`](#forge-sessions-commands) | Lists commands run in terminals |
| [`forge sessions revoke`](#forge-sessions-revoke) | Ends an open session within a second |

### forge sessions list

Lists your open terminal and exec sessions, newest first. Any signed-in user
can list their own. `--all` lists everyone's and needs `user.manage` on the
platform, for example **Platform admin**.

**Synopsis**

```text
forge sessions list [--all]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--all` | flag | off | no | Lists the sessions of every user, not only yours | `--all` |
| `--limit <N>` | integer | `50` | no | Rows per page. `0` prints every row (this command's `--all` means everyone's, not every row) | `--limit 0` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print. The footer under the table says which page comes next | `--page 2` |

The list holds sessions that are open at this moment. Ended sessions are not
listed; use [`forge sessions history`](#forge-sessions-history).

**Examples**

```sh
# Your open sessions
forge sessions list

# Everyone's open sessions
forge sessions list --all

# Ids of your open exec sessions
forge -o json sessions list | jq -r '.result[] | select(.kind == "exec") | .id'
```

**Output**

Captured with no open session:

```text
ID  USER  NODE  LOGIN  KIND  CLIENT  STARTED
```

```json
{
  "result": [],
  "schema": "forge.cli/v1"
}
```

Each session has these fields. The table shows all of them except
`user_id`; `NODE` is the node id and `STARTED` is `started_at`:

| Field | Meaning |
| --- | --- |
| `id` | The session id, 32 hex characters. `forge nodes exec -o json` prints it as `session` |
| `user_id`, `user` | Who opened it: the user id, and the user name or email |
| `server_id` | The node's id |
| `login` | The OS account on the node |
| `kind` | `terminal` or `exec` |
| `client` | `console` or `cli` |
| `started_at` | When it opened, in epoch milliseconds |

Exit codes:

- `0`: success.
- `3`: not signed in.
- `4`: `--all` without `user.manage` on the platform.

**See also**: [`forge sessions revoke`](#forge-sessions-revoke),
[`forge nodes terminal`](/docs/reference/cli/nodes/#forge-nodes-terminal),
[`forge nodes exec`](/docs/reference/cli/nodes/#forge-nodes-exec).

### forge sessions history

Lists terminals that were opened and commands that were sent, newest first.
Needs `remote.history` on the workspace, for example **Auditor**; with `--mine` any signed-in user can list
their own.

**Synopsis**

```text
forge sessions history [--search <text>] [--failed] [--mine] [--user <person>] [--node <node>] [--environment <id>] [--kind <kind>] [--since <when>] [--until <when>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--search <text>`, `--contains <text>` | string | — | no | Only sessions that sent a command with this text in it, in any case | `--search systemctl` |
| `--failed` | flag | off | no | Only commands sent that did not end with exit status 0, or whose result is not known | `--failed` |
| `--mine` | flag | off | no | Only your own terminals | `--mine` |
| `--user <person>` | name, email or id | everyone | no | Only this person's terminals | `--user ann@example.com` |
| `--node <node>` | name or id | all | no | Only this node | `--node lab-a` |
| `--environment <id>` | id | all | no | Only this environment | `--environment <environment-id>` |
| `--session <id>` | id | all | no | Only one terminal session | `--session <session-id>` |
| `--kind <kind>` | `terminal`, `container` or `exec` | all | no | How it was opened | `--kind container` |
| `--since <when>`, `--from <when>` | duration or epoch ms | — | no | Only newer entries | `--since 7d` |
| `--until <when>`, `--to <when>` | duration or epoch ms | — | no | Only older entries | `--until 1d` |
| `--workspace <id>` | id | the server's workspace | no | Another workspace | `--workspace <workspace-id>` |
| `--limit <N>` | integer | `50` | no | Rows per page; `0` prints every row | `--limit 200` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print | `--page 2` |
| `--all` | flag | off | no | Every row, on one page | `--all` |

**Examples**

```sh
# Who opened a terminal in the last week
forge sessions history --since 7d

# Container shells on one node
forge sessions history --node <node-name> --kind container
```

**Output**

The table shows `STARTED`, `ENDED`, `PERSON`, `KIND`, `NODE`, `CONTAINER`,
`LOGIN`, `SENT`, `EXIT`, `RECORDED` and `ID`. `SENT` is the command of
`forge nodes exec` and of an exec through the Docker API, `EXIT` its exit
status; both are empty for a shell. `RECORDED` says whether the node records
the commands that run. JSON carries every field of the
[API](/docs/reference/rest-api/#command-log).

Exit codes:

- `0`: success.
- `3`: not signed in.
- `4`: without `remote.history` and without `--mine`.

**See also**: [See and watch terminal commands](/docs/guides/watch-terminals/).

### forge sessions commands

Lists commands run in terminals, newest first, with the same permission as
[`forge sessions history`](#forge-sessions-history).

**Synopsis**

```text
forge sessions commands [--search <text>] [--started] [--mine] [--user <person>] [--node <node>] [--environment <id>] [--session <id>] [--since <when>] [--until <when>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--search <text>` | string | — | no | Only commands with this text in them, in any case | `--search systemctl` |
| `--started` | flag | off | no | Also commands that scripts and other commands started | `--started` |
| `--mine` | flag | off | no | Only your own terminals | `--mine` |
| `--user <person>` | name, email or id | everyone | no | Only this person's terminals | `--user ann@example.com` |
| `--node <node>` | name or id | all | no | Only this node | `--node lab-a` |
| `--environment <id>` | id | all | no | Only this environment | `--environment <environment-id>` |
| `--session <id>` | id | all | no | Only one terminal session | `--session <session-id>` |
| `--kind <kind>` | `terminal`, `container` or `exec` | all | no | How it was opened | `--kind container` |
| `--since <when>`, `--from <when>` | duration or epoch ms | — | no | Only newer entries | `--since 7d` |
| `--until <when>`, `--to <when>` | duration or epoch ms | — | no | Only older entries | `--until 1d` |
| `--workspace <id>` | id | the server's workspace | no | Another workspace | `--workspace <workspace-id>` |
| `--limit <N>` | integer | `50` | no | Rows per page; `0` prints every row | `--limit 200` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print | `--page 2` |
| `--all` | flag | off | no | Every row, on one page | `--all` |

**Examples**

```sh
# What was run on a node today
forge sessions commands --node <node-name> --since 1d

# Everything one terminal did, scripts included
forge sessions commands --session <session-id> --started --all
```

**Output**

The table shows `AT`, `PERSON`, `NODE`, `CONTAINER`, `ACCOUNT`, `DIRECTORY`,
`LEFT OUT` (commands missing before this one) and `COMMAND`. A row without a
command says how many were missing at the end of the terminal. JSON carries every field of the
[API](/docs/reference/rest-api/#command-log).

Exit codes are those of [`forge sessions history`](#forge-sessions-history).

**See also**: [See and watch terminal commands](/docs/guides/watch-terminals/).

### forge sessions revoke

Ends an open session within a second. You can end your own sessions; ending
someone else's needs `user.manage` on the platform. Audited as
`terminal.revoke`. Before it runs, it asks you to type the session id as you gave it; `--yes` cannot
skip this (see [typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge sessions revoke <ID>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | id | — | yes | The session id from [`forge sessions list`](#forge-sessions-list) | `365286e7038834c998d3eec380bb1dc2` |

The user whose session ends sees it close: `forge nodes terminal` and
`forge nodes exec` exit with `1` and the code `revoked`.

**Examples**

```sh
# End one of your sessions; type the session id when asked
forge sessions revoke <session-id>
```

**Output**

`revoked` and the session as it was listed. Shape from the server's schema;
not captured on a live system. The default output prints the same object
without the wrapper:

```json
{
  "result": {
    "revoked": true,
    "session": {
      "id": "<session-id>",
      "user_id": "<user-id>",
      "user": "<user-name>",
      "server_id": "<node-id>",
      "login": "<login>",
      "kind": "terminal",
      "client": "cli",
      "started_at": 1794590525506
    }
  },
  "schema": "forge.cli/v1"
}
```

Exit codes:

- `0`: the session is ending.
- `1`: the text you typed did not match (`cancelled`).
- `2`: no terminal to confirm on (`confirmation_needs_terminal`).
- `3`: not signed in.
- `6`: no open session with this id. Someone else's session that you may not
  end gives the same answer, so its existence is not revealed.

**See also**: [`forge sessions list`](#forge-sessions-list),
[Browser terminal (SSH)](/docs/guides/terminal/#open-a-session-from-the-command-line).
