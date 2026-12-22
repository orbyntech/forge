---
title: Review your CLI history
description: Find a forge command you ran earlier, see what it printed, follow commands from other terminals and browse them in a live page.
sidebar:
  order: 60
---

This guide shows you how to find a `forge` command you ran earlier on this
machine, read what it printed, and watch new commands as they run. It
helps when a long output scrolled away, when you need the exact command a
script ran, or when you want to know why something failed an hour ago. See
[`forge history`](/docs/reference/cli/history/) for every flag and exactly
what is recorded.

## Before you begin

- The `forge` CLI on Linux, macOS or Windows. No sign-in and no Forge role
  are needed: the history is local to your user account and never leaves
  the machine.
- Recording is on by default. If `FORGE_HISTORY=off` (or `0`, `false`,
  `no`) is set in your shell, unset it.
- What is kept, and where:

  | Item | Value |
  | --- | --- |
  | Location | `FORGE_HISTORY_DIR`, else `~/.local/share/forge/history` (Linux, or `$XDG_DATA_HOME/forge/history`), `~/Library/Application Support/forge/history` (macOS), `%LOCALAPPDATA%\forge\history` (Windows) |
  | Kept for | 7 days |
  | Size cap | 100 MiB in all; `FORGE_HISTORY_MAX_MB` changes it. The oldest days go first |
  | Output per command | Up to 1 MiB |
  | Secrets | Replaced by `•••` before anything is written. Standard input is never recorded. Commands that print a secret, such as `forge vault reveal`, keep no output at all |

## Steps

### 1. List recent commands

```sh
forge history
```

```text
ID                  STARTED                  EXIT  DURATION  CONTEXT  COMMAND
<start-ms>-<pid>    <date and time>          0     412 ms    lab      forge nodes list
<start-ms>-<pid>    <date and time>          4     230 ms    lab      forge vault list
```

The newest 50 commands are listed; `--limit` changes that. `EXIT` is the
[exit code](/docs/reference/cli/#exit-codes), so `4` above means the
server refused the request. `CONTEXT` shows `-` when the command used no
context.

### 2. Narrow the list

Filters combine, so you can go straight to the command you want:

```sh
# Commands that failed in the last day
forge history --since 1d --failed

# Every command whose command line or output contains a word, any case
forge history --grep timeout

# The last 200 commands of the past 12 hours
forge history --since 12h --limit 200
```

`--since` takes a number and a unit: `s`, `m`, `h`, `d` or `w` (`30m`,
`12h`, `2d`, `1w`). A number alone counts days.

### 3. Read what a command printed

Copy the `ID` from the list. A unique prefix of it is enough:

```sh
forge history show <id>
```

The first two lines, on stderr, describe the command; then its output
follows as it was printed, without colours:

```text
# forge nodes list
# exit 0 · 412 ms · <date and time> · /home/<user>
ID          HOSTNAME  NAME   STATUS  …
```

`-o json` prints the whole record instead, including `argv`, `cwd`,
`server` and `output`.

### 4. Follow commands from other terminals

Run this in a second terminal. It prints the last ten matching commands,
then each new one as any terminal on this machine finishes it. This is
useful while a script or an AI agent drives the CLI. Press
<kbd>Ctrl</kbd>+<kbd>C</kbd> to stop.

```sh
forge history --tail
```

```text
<date and time>    0     1.2 s  forge services deploy <service>
Following new commands; Ctrl-C stops.
```

The columns are start time, exit code, duration and command. Filters
apply here too, for example `forge history --tail --failed`. With
`-o json`, each command is one JSON line.

### 5. Browse the history in your browser

```sh
forge history --html --tail
```

```text
Serving live history at http://127.0.0.1:<port>/<random-token>/
(local only; Ctrl-C stops)
```

The page opens in your default browser and updates live. Search commands
and output, filter with **Since** (**Any time**, **Last hour**,
**Last 24 hours**, **Last 2 days**, **Last 7 days**) and **Failed only**,
and click a command to see its command line, exit code, duration and
output. The page is served on the loopback address only. Press
<kbd>Ctrl</kbd>+<kbd>C</kbd> in the terminal to stop it.

Without `--tail`, `forge history --html` writes a one-off page to a file
readable only by you in the temporary directory and prints its `path`.

<!-- screenshot: forge history live HTML page with the search box, Since and Failed only filters, and one command expanded -->

### 6. Keep a command out of the history

Redaction catches values with secret-looking names. When a file or output
holds a secret under an ordinary name, keep the whole command out:

```sh
forge --no-history nodes files cat <node-name> /etc/<app>/config.ini
```

To stop recording for a whole shell session, `export FORGE_HISTORY=off`.

### 7. Clear the history

```sh
forge history clear
```

It deletes every recorded command at once, without asking, and prints the
number of files removed (`cleared_files`) and the directory (`dir`).

## Verify

Run `forge version`, then `forge history --limit 1`. The one row shows
`forge version` with exit code `0`.

## Common mistakes

- **Looking for another user's commands.** The history is per user
  account; `sudo forge …` records into root's history.
- **Expecting commands older than seven days.** They are pruned. Copy what
  you need to keep.
- **Using `--grep` for a value that was redacted.** Secrets are stored as
  `•••`, so searching for them finds nothing, by design.
- **Piping `forge history --tail` into a script and expecting it to end.**
  It runs until you stop it.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `forge history` prints `no rows` | `FORGE_HISTORY=off` is set, the history was cleared, or the filters match nothing | Unset `FORGE_HISTORY`, run a command, and drop filters |
| `forge: could not record history (…)` on stderr | The history directory is not writable | Fix its permissions, or point `FORGE_HISTORY_DIR` at a writable directory |
| `--since 2days: use a number and a unit, such as 30m, 12h, 2d or 1w` | The unit is a word | Use one letter: `2d` |
| `no history entry \`…\`` | The id is wrong or the entry was pruned | List again and copy the id |
| `` `…` matches N entries; give more of the id `` | The prefix is too short | Give more characters of the id |
| `Could not open a browser` | No default browser (an SSH session) | Open the printed path or URL on this machine. The live page listens on loopback only, so forward the port with SSH to view it elsewhere |
| The live page shows **Disconnected** | `forge history --html --tail` was stopped | Run it again; the address changes every run |
| A command's output is missing | It printed a secret, or it was an interactive session such as `forge nodes terminal` | Expected: such output is never stored |

## Next steps

- [`forge history` reference](/docs/reference/cli/history/): redaction,
  storage and output fields.
- [CLI reference](/docs/reference/cli/): global flags and exit codes.
