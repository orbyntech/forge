---
title: Configure analytics retention and limits
description: Change how long analytics data is kept and how much CPU, memory and disk the analytics engine and log searches may use, without restarting Forge.
sidebar:
  order: 61
---

This guide shows you how to change analytics retention, the analytics
engine's CPU cap and memory budget, log search limits, the ingest queue and
the free-disk floor while Forge runs, in the console or with the `forge` CLI. For how these settings work, see
[Analytics and the two databases](/docs/concepts/analytics/#runtime-settings-and-resource-limits).

## Before you begin

- You need the **Platform admin** role. Changing settings and restarting
  the engine uses the Cedar action `analytics.configure` on the platform,
  which sits under the MFA guardrail: sign in with MFA, or step up when
  asked. An API key must be **elevated** (with
  `[security] allow_elevated_tokens` on); see
  [MFA](/docs/guides/mfa/#which-actions-need-mfa). Reading the settings
  needs only `view` on the platform. Anyone else sees **Only platform
  administrators can see analytics settings.**
- Analytics must be on: `[analytics] engine` is not `off`. See
  [Choose and connect databases](/docs/guides/databases/).
- The **CPU and memory** settings (`cpu_quota_vcpu`, `memory_budget_mb`)
  apply to the engines Forge runs itself: the embedded ClickHouse engine
  (Linux only) and DuckDB, which runs inside the analytics worker. They need
  no extra privileges or systemd settings. With an external ClickHouse or
  PostgreSQL the console hides them and the API refuses changes; set CPU
  and memory on that host instead.
- Retention, search, ingestion and disk settings apply with every engine.

:::note
`forge.toml` supplies the defaults
([Configuration: `[analytics]`](/docs/reference/configuration/#analytics)).
What you set here is an override stored in the operational database. It
survives restarts and upgrades and wins over `forge.toml` until you reset
it. That way you can change limits without shell access or a restart.
:::

## Change a setting

### In the console

1. Open **Admin → Settings** and select the **Analytics** tab. The top
   panel names the engine and shows its current CPU, memory, free disk and
   ingest queue, so you can see the effect of a change. For DuckDB, which
   runs inside the analytics worker, CPU and **Process memory** are the
   worker's own, and CPU shows the DuckDB thread count after the slash.
   CPU reads `—` until the second sample, about 10 seconds after start.
2. Find the setting in its group: **Retention**, **CPU and memory**, and
   **Search, ingestion and disk protection**. Each row shows the
   `forge.toml` value, your override and the value in effect.
3. Change the values you want:
   - Leave a field empty, or reset it, to go back to the `forge.toml` value.
   - `0` turns off the CPU cap and the search lookback, and keeps the
     engine default for search threads and memory per query.
   - **Minute-level history** also sets how long per-minute container
     metrics (`container_metrics_1m`) are kept, and **Hourly rollups** sets
     it for hourly container metrics (`container_metrics_1h`).
   - The **CPU cap** rounds up to whole CPUs: `1.5` pins the engine to 2
     CPUs.
   - A retention shorter than now is marked **Shorter than now: older data
     is deleted after saving.**
4. Select **Save**. If you shorten a retention period, **Confirm the
   change** lists what will be deleted; select **Save anyway** to go on.

   :::caution
   Shortening retention makes existing data older than the new limit
   eligible for deletion. The engine removes it in the background; you
   cannot recover it.
   :::

5. Read the result per setting in the **Last apply** panel. `applied` means
   the engine or Forge reports the new value. Any other status comes with a
   reason; see [Troubleshooting](#troubleshooting).

![Settings, Analytics tab with the engine and worker panels and the Retention group, where Log history shows the forge.toml value of 30 days and an override of 14 days](../../../assets/screenshots/analytics-settings-retention.webp)

### With the CLI or the API

There is no typed `forge` command for these settings. Use
[`forge api request`](/docs/reference/cli/api/#forge-api-request), which
checks the body against the server's schema before it sends it:

```sh
# Read every setting, its bounds and the value in effect
forge -o json api request GET /api/v1/analytics/settings \
  | jq '.result.settings[] | {setting, configured, override_value, effective}'

# Keep logs 14 days and give the engine 2 GiB
echo '{"settings": {"app_logs_days": 14, "memory_budget_mb": 2048}, "confirm": {"shorten_retention": true}}' \
  | forge api request PUT /api/v1/analytics/settings --body @- --yes
```

The answer is an apply report, one result per changed setting:

```json
{"at": <epoch-ms>, "results": [
  {"setting": "app_logs_days", "status": "applied", "effective": 14, "message": null},
  {"setting": "memory_budget_mb", "status": "applied", "effective": 2048, "message": null}]}
```

Send `null` for a setting to remove its override. Without
`"confirm": {"shorten_retention": true}`, a shorter retention is refused
with `409` `confirmation_required` and nothing is stored: the same
safeguard as the console's confirmation. Every setting, its unit and its
bounds are listed in
[REST API: Analytics settings](/docs/reference/rest-api/#analytics-settings).
Each change is audited as `analytics.settings.update`.

## Restart the engine for a new memory budget or CPU cap

The embedded engine usually picks up a new memory budget on its own within
about 15 seconds. When it does not, the setting reports `pending_restart`.
A new CPU cap pins the engine at once, but its thread pools resize only
when it restarts, so the console shows the restart banner. Restarts apply
to the embedded engine only.

1. On the **Analytics** tab, in the **Pending analytics restart** banner,
   select **Restart now**. The dialog explains what happens; confirm.
   Or select **Schedule…** and pick a time up to 7 days ahead, for example
   a quiet hour.
2. To call off a scheduled restart, select **Cancel** in the
   **Analytics restart scheduled** banner.

With the CLI:

```sh
# Restart now
forge api request POST /api/v1/analytics/restart --yes

# Schedule it (epoch milliseconds, at most 7 days ahead)
echo '{"at": <epoch-ms>}' | forge api request POST /api/v1/analytics/restart --body @- --yes

# Cancel the schedule (asks you to type the path)
forge api request DELETE /api/v1/analytics/restart
```

These are audited as `analytics.restart` and `analytics.restart.cancel`.

Forge itself stays up during the restart. Node history and log searches
report analytics as unavailable for a few seconds, and log ingest answers
`503` until the engine is back; senders that retry lose nothing.

## Verify

- The **Analytics** tab shows the new value as in effect. With a CPU cap,
  the **CPU** cell shows the CPUs the engine may run on after the `/`.
- With the CLI:

  ```sh
  forge -o json api request GET /api/v1/analytics/settings \
    | jq '{pending_restart: .result.pending_restart, last_apply: .result.last_apply.results}'
  ```

  `pending_restart` is `false`, and `last_apply` lists every changed
  setting as `applied`.
- **Observe → Audit log** has an `analytics.settings.update` entry with the
  old and new values.

## Common mistakes

- **Shortening retention to free disk at once.** Old data goes in
  background merges, not instantly. Free disk first if ingest is already
  refused.
- **Editing `forge.toml` while an override exists.** The override wins.
  Reset the field in the console, or send `null`, to fall back to the file.
- **Setting a CPU cap above the CPUs Forge itself may use.** The kernel
  refuses it (`failed`).
- **Setting CPU or memory for an external ClickHouse here.** Forge refuses
  it with `managed_externally`; configure that host.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `cpu_quota_vcpu` is `failed`: "cannot set the analytics engine's CPU affinity …" | The kernel refused the affinity, for example because Forge itself may use fewer CPUs than the cap | Lower the cap, or check the CPUs Forge may use: `grep Cpus_allowed_list /proc/$(pidof forge-server)/status` |
| `cpu_quota_vcpu` is `pending_restart`: "applied when the engine starts" | The engine is not running | Nothing to do; it is pinned when it starts |
| `memory_budget_mb` is `pending_restart` | The engine did not pick up the new budget | Restart the engine now or schedule it; see [Restart the engine](#restart-the-engine-for-a-new-memory-budget-or-cpu-cap) |
| Saving answers `409` `managed_externally` | The engine is an external ClickHouse or PostgreSQL (or analytics is off): CPU and memory belong to that host | Set them on that host, for example `max_server_memory_usage` and `max_threads` in its configuration |
| The log says "`[analytics] memory_limit_mb` is no longer used" | `forge.toml` still sets the removed hard memory limit | Delete the line; use `embedded_memory_mb` for the engine's memory cap |
| Retention is `failed`: "the analytics database refused the change" | With an external ClickHouse, Forge's user lacks `ALTER` on the analytics tables | Grant `ALTER` on the analytics database's tables to the user in `[analytics] url`, then save again |
| Retention is `pending` | The analytics database or the analytics worker is unreachable, or analytics is off | The stored value applies when the database is reachable, the worker runs again, or analytics is turned on |
| `409` `confirmation_required` from the API | A retention setting got shorter without `confirm.shorten_retention` | Read `detail`, then send again with `"confirm": {"shorten_retention": true}` |
| Saving answers `403` `step_up_required` | The session has no MFA verification | Step up with your code or passkey, then save again |
| Log ingest answers `503 ingest_disk_low` | The engine has less free disk than `min_free_disk_mb` | Free disk, or shorten retention so merges drop old parts |
| Log ingest answers `503 ingest_busy` | More request bodies are queued than `ingest_max_queued_mb`, or over 4,096 requests | Raise `ingest_max_queued_mb`, or have senders batch more |
| Log searches answer `503 search_busy` | `search_max_concurrent` searches are already running | Retry, or raise the limit if the engine has CPU to spare |
| Analytics answers `503 analytics_worker_down`; the **Analytics worker** panel shows `restarting` | The worker exited, stopped answering or passed `worker_memory_limit_mb`, and Forge is restarting it | Wait a few seconds. If **Last restart** keeps saying **memory limit**, raise `[analytics] worker_memory_limit_mb` and restart forge-server; each restart is in the audit log as `analytics.worker.restart` |
| The **Analytics worker** panel shows `binary missing`; **Logs** says "analytics unavailable: the forge-analytics-worker binary is not installed next to forge-server"; analytics answers `503 analytics_worker_missing`; the server log has one error naming the path | The `forge-analytics-worker` binary is not next to `forge-server` (or at `[analytics] worker_binary`), for example after copying only `forge-server` or a self-update from an older release. Forge does not retry starting it in a loop | Install the release package again (`install.sh`), copy `forge-analytics-worker` (`forge-analytics-worker.exe` on Windows) next to `forge-server`, or set `[analytics] worker_binary`. Forge looks for the file every 30 seconds and starts the worker when it appears; a changed `worker_binary` needs a restart of forge-server |
| The **Analytics worker** panel shows `restarting` with "cannot start …/forge-analytics-worker" | The binary is there but cannot run, for example it is not executable or is for another platform | Install the release package again (`install.sh`), or fix the file's permissions |
| The **Analytics worker** panel shows `incompatible` | The worker binary is from another release than forge-server | Install the matching release, then restart forge-server |

## Next steps

- [Analytics and the two databases](/docs/concepts/analytics/) explains
  retention and how the engine's CPU and memory limits work.
- [Configuration: `[analytics]`](/docs/reference/configuration/#analytics)
  lists the `forge.toml` defaults.
- [REST API: Analytics settings](/docs/reference/rest-api/#analytics-settings)
  documents every field and status.
- [Send and search service logs](/docs/guides/application-logs/).
