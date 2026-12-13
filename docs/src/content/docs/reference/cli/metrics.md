---
title: forge metrics
description: Show the average CPU and memory use of the whole fleet, or of one cluster, over time, from the command line.
sidebar:
  order: 7.6
---

`forge metrics` shows how busy the fleet is over time: the average CPU and
memory use of the nodes you can see, or of one cluster's nodes. It uses
`GET /api/v1/metrics/history`, the same data as the fleet chart in the
console. For one node, use
[`forge nodes metrics`](/docs/reference/cli/nodes/#forge-nodes-metrics) (live) or
[`forge nodes history`](/docs/reference/cli/nodes/#forge-nodes-history) (over
time). Every command takes the [global flags](/docs/reference/cli/#global-flags).

## Commands

| Command | What it does |
| --- | --- |
| [`forge metrics history`](#forge-metrics-history) | Average CPU and memory of the fleet or one cluster over a time window |

### forge metrics history

Prints one point per time bucket: the average CPU and memory use, in percent,
of the nodes you can view (`view` on each node). Nodes you cannot view are
left out of the average. The server returns at most 500 points; when you do
not pass `--bucket` it picks a width that fits the window into them.

**Synopsis**

```text
forge metrics history [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--cluster <CLUSTER>` | cluster id, name or abbreviation | every cluster | no | Only the nodes of this cluster | `--cluster lab` |
| `--from <TIME>` | epoch ms, or a duration back from now (`90s`, `30m`, `12h`, `7d`) | 24 hours before `--to` | no | Start of the window | `--from 7d` |
| `--to <TIME>` | epoch ms, or a duration back from now | now | no | End of the window. Must be after `--from` | `--to 1h` |
| `--bucket <BUCKET>` | `minute`, `hour`, `day`, or a whole number of seconds above 0 | picked by the server | no | Width of each point | `--bucket hour` |

**Examples**

```sh
# The last 24 hours of the whole fleet
forge metrics history

# One cluster over the last week, one point per hour
forge metrics history --cluster lab --from 7d --bucket hour

# Peak CPU of the last day, for a report
forge -o json metrics history | jq '[.result.points[].cpu_pct] | max'
```

**Output**

```text
$ forge metrics history --cluster lab --from 3h --bucket hour
TIME                 CPU %  MEM %
2026-12-13 07:00:00  12.4   41.8
2026-12-13 08:00:00  18.9   43.2
2026-12-13 09:00:00  15.1   42.7
```

```json
$ forge -o json metrics history --cluster lab --from 3h --bucket hour
{
  "result": {
    "points": [
      { "cpu_pct": 12.41, "mem_pct": 41.83, "t": 1797145200000 },
      { "cpu_pct": 18.87, "mem_pct": 43.2, "t": 1797148800000 },
      { "cpu_pct": 15.06, "mem_pct": 42.71, "t": 1797152400000 }
    ]
  },
  "schema": "forge.cli/v1"
}
```

`t` is the start of the bucket, in epoch milliseconds. The table rounds the
percentages to one decimal; `-o json` prints them as the server sends them.
A bucket with no samples has no point. Shape from the API types; not
captured on a live system.

Exit codes: `0` success, also with no points; `2` an invalid `--from`, `--to`
or `--bucket`, `--from` not before `--to`, or an ambiguous cluster name; `3`
not signed in; `6` no such cluster; `9` server unreachable.

**See also**: [`forge nodes history`](/docs/reference/cli/nodes/#forge-nodes-history),
[`forge clusters list`](/docs/reference/cli/clusters/#forge-clusters-list).
