---
title: forge history
description: List, search, follow and replay the forge commands run on this machine, with their exit codes and redacted output, or open them as a live HTML page.
sidebar:
  order: 29
---

`forge history` shows the `forge` commands run on this machine: when and
where each ran, its command line, exit code, duration, context and server,
and what it printed. The history is local to your user account and never
leaves the machine. It takes the [global flags](/docs/reference/cli/#global-flags).
For a walkthrough, see [Review your CLI history](/docs/guides/cli-history/).

## Commands

| Command | What it does |
| --- | --- |
| [`forge history`](#forge-history) | Lists recent commands, follows new ones, or opens them as an HTML page |
| [`forge history show`](#forge-history-show) | Prints one command's recorded output |
| [`forge history clear`](#forge-history-clear) | Deletes the whole history |

## What is recorded

Every `forge` invocation is recorded when it ends, including failed ones,
usage errors and commands stopped with Ctrl-C (exit code `130`).
`forge history` itself is not recorded.

| Field | Description |
| --- | --- |
| `id` | `<start-ms>-<pid>`, unique on this machine |
| `started_at` | Start time, epoch milliseconds |
| `duration_ms` | Run time in milliseconds |
| `exit_code` | The process exit code (see [Exit codes](/docs/reference/cli/#exit-codes)) |
| `cwd` | The working directory |
| `argv` | The command line, with secret values replaced by `•••` |
| `context`, `server` | The context and server the command used, when there was one |
| `output` | stdout and stderr in the order printed, colours removed, secrets replaced by `•••` |
| `truncated_bytes` | Output beyond 1 MiB that was not kept; the output ends with a `[… N more bytes not recorded]` line |
| `version` | The CLI version that ran the command |

Recording does not change what you see: output is copied as it is printed,
so long and streaming commands (`logs --follow`, `jobs watch`) still stream.
The raw byte streams of interactive sessions (`nodes terminal`, `nodes ssh`,
`docker` attach) are not recorded; their status lines are.

### Redaction

Secrets are removed before anything is written to disk:

- **Command line**: the value of any flag or argument whose name contains
  `secret`, `token`, `password`, `passphrase`, `key` or `credential`
  (`--token`, `--password`, `--secret-env NAME=value` keeps `NAME=`),
  but not names that only describe one (`--key-id`, `--token-prefix`).
- **Output**: Forge one-time tokens (`fk_…`, `flk_…`, `whk_…`), `Bearer …`
  values, JWTs, and the value of every JSON, YAML, XML, key/value or
  `NAME=value` field with a secret name (`"token": "…"`, `password: …`).
- **Standard input** is never recorded, so passwords typed at a prompt or
  piped in are never stored.
- The userinfo part of a server URL (`user:pass@`) is dropped.
- Commands that print a secret keep no output at all, only the command line,
  exit code and the note `[output not recorded: this command prints a
  secret]`: `vault reveal`, `services reveal-env`, `api-keys create`,
  service account token issue, `nodes enroll-token`, webhook create and
  rotate, log key create and reveal, SFTP connection details, and
  `docker inspect --reveal-env`.

:::caution
Redaction matches names and known token formats. A secret printed under an
unremarkable name (for example a file you `cat`) is stored as printed. Use
`--no-history` for such a command, or `FORGE_HISTORY=off` for a session.
:::

### Storage

One JSON-lines file per UTC day (`YYYY-MM-DD.jsonl`), in:

| OS | Directory |
| --- | --- |
| Linux | `$XDG_DATA_HOME/forge/history/`, default `~/.local/share/forge/history/` |
| macOS | `~/Library/Application Support/forge/history/` |
| Windows | `%LOCALAPPDATA%\forge\history\` |

`FORGE_HISTORY_DIR` overrides the directory. On Linux and macOS the
directory is `0700` and the files `0600`; on Windows they inherit your
profile's permissions. Each write takes an exclusive lock on the day file, so
terminals that finish at the same time never mix their lines. Files older
than 7 days are deleted on each write and skipped on each read. When all
files together exceed the size cap (100 MiB, `FORGE_HISTORY_MAX_MB`), the
oldest days are deleted first; once today's file alone fills the cap, further
commands that day are not recorded and `forge` warns on stderr.

If the history cannot be written, the command still exits with its own code
and `forge` prints one warning on stderr.

**Environment variables**

| Variable | Type | Default | Description | Example |
| --- | --- | --- | --- | --- |
| `FORGE_HISTORY` | string | on | `off`, `0`, `false` or `no` stops recording | `FORGE_HISTORY=off` |
| `FORGE_HISTORY_DIR` | path | see above | Where the day files live | `FORGE_HISTORY_DIR=/tmp/forge-history` |
| `FORGE_HISTORY_MAX_MB` | integer (MiB) | `100` | Total size of all day files before the oldest are deleted | `FORGE_HISTORY_MAX_MB=20` |

### forge history

Lists the most recent recorded commands, oldest first. With `--tail` it
prints the last ten and then each new command as any terminal on this
machine finishes it, until Ctrl-C. With `--html` it writes a self-contained
page (inline styles and scripts, light and dark, search, **Failed only** and
**Since** filters, entries that expand to show the command line, exit code,
duration and output) to an owner-only file in the temporary directory and
opens it in your browser.

`--html --tail` serves that page live instead: a small HTTP server on
`127.0.0.1` with a random port and a random path that changes every run. The
page polls it every second and adds commands as they finish. It answers only
`GET` requests that carry the path and a `Host` of that address, and stops
on Ctrl-C.

**Synopsis**

```text
forge history [--since <age>] [--grep <text>] [--failed] [--limit <n>] [--tail] [--html]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--since` | duration | all | no | Only commands started within this time: a number with `s`, `m`, `h`, `d` or `w` (a bare number is days) | `--since 2d` |
| `--grep` | string | none | no | Only commands whose command line or output contains this text, any case | `--grep timeout` |
| `--failed` | flag | off | no | Only commands with a non-zero exit code | `--failed` |
| `--limit` | integer | `50` | no | Most recent matching commands to list (or to put on the page) | `--limit 200` |
| `--tail` | flag | off | no | Keep running and print commands as they finish | `--tail` |
| `--html` | flag | off | no | Write an HTML page and open it; live with `--tail` | `--html` |

**Examples**

```sh
# What failed in the last two days?
forge history --since 2d --failed
# Every deploy, as JSON
forge -o json history --grep "deploy apply"
# Watch what other terminals run
forge history --tail
# Browse the history in the browser, updating live
forge history --html --tail
```

**Output**

```text
$ forge history --limit 2
ID                     STARTED                  EXIT  DURATION  CONTEXT  COMMAND
1796224697934-2991324  2026-12-02 15:18:17 UTC  2     57 ms     lab      forge nodes lst
1796224705152-2991430  2026-12-02 15:18:25 UTC  130   3.0 s     lab      forge --token ••• nodes list
```

`-o json` prints the list rows: `id`, `started_at`, `exit_code`,
`duration_ms`, `duration`, `cwd`, `context`, `server`, `command`, `argv` and
`output_bytes` (use `show` for the output itself). With `--tail`, machine
formats print one JSON object per line. `--html` prints `{"path": …,
"entries": …}`.

Exit codes: `0`; `2` for a `--since` value that is not a duration.

### forge history show

Prints one command's recorded output, as it was printed (redacted, without
colours). A two-line header with the command, exit code, duration, time and
directory goes to stderr. `-o json` prints the whole entry.

**Synopsis**

```text
forge history show <id>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | string | | yes | The entry's id, or a prefix of it that matches one entry | `1796224705152` |

**Examples**

```sh
forge history show 1796224705152-2991430
forge -o json history show 1796224705152 | jq -r .result.output
```

Exit codes: `0`; `2` when the prefix matches more than one entry; `6` when
no entry matches.

### forge history clear

Deletes every day file in the history directory. It does not prompt.

**Synopsis**

```text
forge history clear
```

**Output**

```text
$ forge history clear
cleared_files  3
dir            /home/<user>/.local/share/forge/history
```

**See also**: [Review your CLI history](/docs/guides/cli-history/),
[Global flags](/docs/reference/cli/#global-flags).
