---
title: Review your CLI history
description: Find a forge command you ran earlier, see what it printed, follow commands from other terminals and browse them in a live page.
sidebar:
  order: 60
---

This guide shows you how to find a `forge` command you ran earlier on this
machine, read what it printed, and watch new commands as they run. The
history stays on your machine for seven days and at most 100 MiB
(`FORGE_HISTORY_MAX_MB` changes the cap; the oldest days go first). Commands
that print a secret keep no output in the history. See
[`forge history`](/docs/reference/cli/history/) for every flag and what is
recorded.

## Before you begin

- The `forge` CLI on Linux, macOS or Windows. No sign-in is needed: the
  history is local.
- Recording is on by default. If `FORGE_HISTORY=off` is set in your shell,
  unset it.

## Steps

1. Find the commands that failed today:

   ```sh
   forge history --since 1d --failed
   ```

2. Copy the `ID` of the one you want and print its output:

   ```sh
   forge history show <id>
   ```

3. Search every command and its output for a word:

   ```sh
   forge history --grep timeout
   ```

4. In a second terminal, follow commands as they finish anywhere on this
   machine. Press Ctrl-C to stop.

   ```sh
   forge history --tail
   ```

5. Open the history in your browser, updating live:

   ```sh
   forge history --html --tail
   ```

   Search, filter by **Failed only** or **Since**, and click a command to see
   its command line, exit code, duration and output. Press Ctrl-C in the
   terminal to stop the page.

6. Keep a command out of the history when its output holds a secret under an
   ordinary name:

   ```sh
   forge --no-history nodes files cat <node-name> /etc/<app>/config.ini
   ```

## Verify

Run `forge version`, then `forge history --limit 1`. The last line shows
`forge version` with exit code `0`.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `forge history` lists nothing | `FORGE_HISTORY=off` is set, or the history was cleared | Unset `FORGE_HISTORY` and run a command |
| `forge: could not record history (…)` on stderr | The history directory is not writable | Fix its permissions, or point `FORGE_HISTORY_DIR` at a writable directory |
| `--html` prints a path but no browser opens | No default browser (an SSH session) | Copy the file to a machine with a browser, or open the printed path there |
| The live page shows **Disconnected** | `forge history --html --tail` was stopped | Run it again; the address changes every run |

## Next steps

- [`forge history` reference](/docs/reference/cli/history/): redaction,
  storage and output fields.
- [CLI reference](/docs/reference/cli/): global flags and exit codes.
