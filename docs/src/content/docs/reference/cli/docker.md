---
title: forge docker
description: List containers across nodes, enable, check and disable a node's Docker Engine API over mutual TLS, list the forwarded calls, and make one Engine API call through Forge.
sidebar:
  order: 9
---

`forge docker` manages a node's Docker Engine API endpoint (dockerd on TCP
with mutual TLS) and makes Engine API calls through the control plane. For
how it works, see [Docker Engine API](/docs/concepts/docker-engine-api/); for the
task, see [Use a node's Docker Engine API](/docs/guides/docker-engine-api/).
Every command takes the [global flags](/docs/reference/cli/#global-flags).

Who may run what: `endpoint show`, `endpoint check` and `read`-class calls
need `server.manage` on the node. `endpoint enable` and `endpoint disable`
need `server.command` with an MFA-verified session. Engine API calls need
the action of their class; see the
[catalog](/docs/reference/docker-api-catalog/#classes). `catalog` needs `view`.
`inspect` needs `server.manage` on the node; `inspect --reveal-env` needs
`container.inspect_env` with an MFA-verified session.

The sample output below comes from a lab node `lab-c` (addresses changed to
the `192.0.2.0/24` documentation range).

## Commands

| Command | What it does |
| --- | --- |
| [`forge docker ps`](#forge-docker-ps) | Lists the containers of every node you may manage, or of one cluster or node |
| [`forge docker endpoint show`](#forge-docker-endpoint-show) | Shows the endpoint's state, address, versions and last error |
| [`forge docker endpoint enable`](#forge-docker-endpoint-enable) | Turns the endpoint on: dockerd restarts and listens on TCP with mutual TLS |
| [`forge docker endpoint disable`](#forge-docker-endpoint-disable) | Turns it off and forgets the node's Docker CA |
| [`forge docker endpoint check`](#forge-docker-endpoint-check) | Asks dockerd now and records its version or the failure |
| [`forge docker catalog`](#forge-docker-catalog) | Lists every Engine API call Forge forwards, with the Forge action it needs |
| [`forge docker api`](#forge-docker-api) | Makes one Engine API call on a node and streams the answer |
| [`forge docker inspect`](#forge-docker-inspect) | Shows one container's details through the node's agent, optionally with its environment values |

Exit codes follow the [common exit codes](/docs/reference/cli/#exit-codes):
`0` success, `2` invalid flags, a bad path or a `400`/`413` answer, `3` not
signed in, `4` the action is denied, `5` a second factor is needed, `6` no
such node or the path is not in the catalog, `7` the endpoint is not
enabled (`docker_endpoint_unavailable`), `9` the server or dockerd is
unreachable (`502`), `10` the enable or disable job failed.

### forge docker ps

Lists the containers of many nodes at once. The server asks each node's
agent for its containers and merges the answers, so it works without the
Engine API endpoint. Uses `GET /api/v1/docker/containers`. Nodes you may not
manage (`server.manage`) are left out. A node that does not answer in time
does not fail the command: the table shows the others, and a
`not read: <node>: <error>` line on standard error names it.

**Synopsis**

```text
forge docker ps [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--cluster <CLUSTER>` | cluster id, name or abbreviation | every cluster | no | Only the nodes of this cluster | `--cluster lab` |
| `--node <NODE>` | node id, host name or name | every node | no | Only this node | `--node lab-c` |

**Examples**

```sh
# Every container you may see
forge docker ps

# The containers of one cluster
forge docker ps --cluster lab

# Containers that are not running, as node/name pairs
forge -o json docker ps | jq -r '.result.nodes[] | .node_name as $n | .containers[] | select(.state != "running") | "\($n)/\(.name)"'
```

**Output**

```text
$ forge docker ps --cluster lab
NODE   ID            NAME                       IMAGE                                  STATE    STATUS
lab-b  3f9a1c0d2e7b  forge-app-shop-prod-api    registry.example.com/shop/api:1.5.0    running  Up 3 hours
lab-c  b81d44e09c12  forge-app-shop-prod-web    registry.example.com/shop/web:2.0.1    running  Up 3 hours
lab-c  0c55e7a1f390  redis                      redis:7-alpine                         exited   Exited (0) 2 days ago
not read: lab-d: agent offline
```

```json
$ forge -o json docker ps --node lab-c
{
  "result": {
    "nodes": [
      {
        "containers": [
          {
            "id": "b81d44e09c12a7f3e5d6c4b2a1908f7e6d5c4b3a2918f7e6d5c4b3a2918f7e6",
            "image": "registry.example.com/shop/web:2.0.1",
            "name": "forge-app-shop-prod-web",
            "state": "running",
            "status": "Up 3 hours"
          }
        ],
        "node_id": "01900000-0000-7000-8000-000000000022",
        "node_name": "lab-c",
        "ok": true
      }
    ]
  },
  "schema": "forge.cli/v1"
}
```

The table shortens ids to 12 characters; `-o json` keeps the full id and
every field the server sends. A node that did not answer has `"ok": false`
and an `error`. Shape from the API types; not captured on a live system.

Exit codes: `0` success, even when some nodes did not answer; `2` an
ambiguous cluster or node name; `3` not signed in; `6` no such cluster or
node; `9` server unreachable.

**See also**: [`forge docker inspect`](#forge-docker-inspect),
[`forge services list`](/docs/reference/cli/services/#forge-services-list).

### Endpoint table

`show`, `check`, `enable` and `disable` print the endpoint with these
columns. `-o json` prints every field of the
[endpoint object](/docs/reference/rest-api/#docker-engine-api).

| Column | Field | Meaning |
| --- | --- | --- |
| `STATE` | `state` | `disabled`, `pending`, `enabled` or `failed` |
| `HOST` | `host` | The address the control plane dials |
| `PORT` | `port` | The TCP port dockerd listens on |
| `ENGINE` | `engine_version` | Docker's version, from `/version` |
| `API` | `api_version` | Docker's Engine API version |
| `ERROR` | `last_error` | Why the last enable or check failed |

### forge docker endpoint show

```sh
forge docker endpoint show <node>
```

| Argument | Type | Meaning |
| --- | --- | --- |
| `<node>` | string, required | Node id, host name or name |

```
$ forge docker endpoint show lab-c
STATE    HOST        PORT  ENGINE   API   ERROR
enabled  192.0.2.12  2376  29.10.0  1.57  -
```

A node without the endpoint shows `disabled` with every other column `-`.

### forge docker endpoint enable

Starts a `docker.endpoint.enable` job (steps `prepare`, `sign`, `apply`,
`verify`), waits for it and prints the endpoint. Enabling restarts dockerd.
Audited as `docker.endpoint.enable`.

```sh
forge docker endpoint enable <node> [--host <address>] [--port <port>] [--listen <ip>] [--acknowledge-restart] [--no-wait]
```

| Argument or flag | Type | Default | Meaning |
| --- | --- | --- | --- |
| `<node>` | string, required | | Node id, host name or name |
| `--host` | string | The address the node's agent connects from | Address the control plane dials: an IP address or a DNS name |
| `--port` | integer | `2376` | TCP port dockerd listens on; `1024` or higher |
| `--listen` | IP address | `--host`, when it is one of the node's addresses | Address dockerd binds. `0.0.0.0` listens on all addresses. Loopback and multicast are refused |
| `--acknowledge-restart` | flag | off | Accept that running containers stop while dockerd restarts (`live-restore` off). Without it the job fails at `prepare` when containers run |
| `--no-wait` | flag | off | Print `{job_id}` once the job is queued instead of waiting (the wait is up to 10 minutes) |

```
$ forge docker endpoint enable lab-c
error: job 01a1ed4a-9e18-7030-a1a2-a1a7d7665ff4 failed: step `prepare`: enabling restarts dockerd and 3 running container(s) stop (live-restore is off); containers with a restart policy start again. Enable it again with `acknowledge_restart` [job_failed]

$ forge docker endpoint enable lab-c --acknowledge-restart
STATE    HOST        PORT  ENGINE   API   ERROR
enabled  192.0.2.12  2376  29.10.0  1.57  -
```

```sh
# Dial a NAT address, bind the node's private address, use port 12376
forge docker endpoint enable <node> --host 203.0.113.7 --listen 10.0.0.5 --port 12376 --acknowledge-restart
```

### forge docker endpoint disable

Starts a `docker.endpoint.disable` job (steps `remove`, `forget`), waits for
it and prints the endpoint. The node removes the listener and restarts
dockerd; the control plane deletes the node's Docker CA. Audited as
`docker.endpoint.disable`. Fails with exit code `7` when the endpoint is not
enabled.

```sh
forge docker endpoint disable <node> [--force] [--no-wait]
```

| Argument or flag | Type | Default | Meaning |
| --- | --- | --- | --- |
| `<node>` | string, required | | Node id, host name or name |
| `--force` | flag | off | Forget the endpoint without asking the node (when the node is gone). The node keeps its listener until you remove `/etc/systemd/system/docker.service.d/forge-tls.conf` |
| `--no-wait` | flag | off | Print `{job_id}` once the job is queued instead of waiting |

```
$ forge docker endpoint disable lab-c
STATE     HOST  PORT  ENGINE  API  ERROR
disabled  -     -     -       -    -
```

### forge docker endpoint check

Calls `/version` on dockerd now and records the versions, or the error, on
the endpoint. A `pending` or `failed` endpoint becomes `enabled` when dockerd
answers. Fails with exit code `7` when the endpoint is not enabled.

```sh
forge docker endpoint check <node>
```

| Argument | Type | Meaning |
| --- | --- | --- |
| `<node>` | string, required | Node id, host name or name |

```
$ forge docker endpoint check lab-c
STATE    HOST        PORT  ENGINE   API   ERROR
enabled  192.0.2.12  2376  29.10.0  1.57  -
```

### forge docker catalog

Lists every Engine API call Forge forwards (`GET /api/v1/docker/catalog`).
The full list is in the [Docker Engine API catalog](/docs/reference/docker-api-catalog/).

```sh
forge docker catalog [--class <class>]
```

| Flag | Type | Default | Meaning |
| --- | --- | --- | --- |
| `--class` | `read`, `manage`, `exec` or `admin` | all | Only calls of this class |

Columns: `METHOD`, `PATH`, `CLASS`, `ACTION` (the Forge action before body
checks) and `OP` (the audit op). `-o json` adds `transfer`.

```
$ forge docker catalog --class admin
METHOD  PATH                  CLASS  ACTION          OP
POST    /auth                 admin  server.command  system.auth
POST    /build                admin  server.command  image.build
POST    /images/load          admin  server.command  image.load
...
```

### forge docker api

Makes one Engine API call on a node through the control plane and streams
the answer to stdout, or to `--out-file`. There is no overall time limit, so
`GET /events` and logs with `follow=1` run until you press Ctrl-C. Calls
outside the `read` class are audited as `docker.api`.

```sh
forge docker api <node> <method> <path> [--data <JSON>|--upload <FILE>] [--out-file <FILE>]
```

| Argument or flag | Type | Default | Meaning |
| --- | --- | --- | --- |
| `<node>` | string, required | | Node id, host name or name |
| `<method>` | string, required | | `GET`, `HEAD`, `POST`, `PUT` or `DELETE` (any case) |
| `<path>` | string, required | | Engine API path with an optional version prefix and query string: `/containers/json?all=1`, `/v1.47/images/nginx:1.27/json`. The leading `/` is optional |
| `--data` | JSON string, or `@file` | none | JSON request body, sent as `application/json`. `@create.json` reads it from a file. Cannot be used with `--upload` |
| `--upload` | file path | none | Raw request body from a file, sent as `application/x-tar` (archive uploads, image loads, builds) |
| `--out-file` | file path | stdout | Write the answer to this file |

Attach, exec start and BuildKit sessions upgrade the connection and do not
work here; see [Exec with curl](/docs/guides/docker-engine-api/#exec-with-curl).
On a `4xx` or `5xx` answer the CLI prints the error and exits with the
matching code.

```
$ forge docker api lab-c POST '/images/create?fromImage=busybox&tag=1.36'
...
{"status":"Status: Downloaded newer image for busybox:1.36"}

$ forge docker api lab-c POST '/containers/create?name=web-test' --data '{"Image":"busybox:1.36","Cmd":["sh","-c","sleep 300"]}'
{"Id":"86c1d79aadf4…","Warnings":[]}

$ forge docker api lab-c GET /containers/x/secret
error: not a Docker Engine API path Forge forwards: GET /containers/x/secret [docker_unknown_endpoint]
```

More examples:

```sh
forge docker api <node> GET '/containers/json?all=1'
forge docker api <node> GET '/containers/web-test/logs?stdout=1&stderr=1&tail=100'
forge docker api <node> GET '/containers/web-test/archive?path=/etc' --out-file etc.tar
forge docker api <node> PUT '/containers/web-test/archive?path=/tmp' --upload files.tar
forge docker api <node> DELETE '/containers/web-test?force=1'
```

:::tip
In Git Bash on Windows, MSYS turns an argument that starts with `/` into a
Windows path. Run `export MSYS_NO_PATHCONV=1`, or leave out the leading
slash: `forge docker api <node> GET version`.
:::

### forge docker inspect

Shows one container's details through the node's agent
(`POST /api/v1/servers/{id}/containers` with `op: "inspect"`). It works
without the Docker Engine API endpoint. Needs `server.manage` on the node.
Without `--reveal-env` the result lists only the environment variable names
(`env_keys`).

**Synopsis**

```text
forge docker inspect [OPTIONS] <NODE> <CONTAINER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | — | yes | Node id, host name or name | `lab-c` |
| `<container>` | string | — | yes | Container id or name: `[A-Za-z0-9][A-Za-z0-9_.-]`, at most 128 characters | `web-test` |
| `--reveal-env` | flag | off | no | Also return the environment values as `env: [{key, value}]`. Needs `container.inspect_env` (in `platform_admin`, `workspace_admin` and `operator`) and an MFA-verified session. The values are not stored with the job. Audited as `container.env.reveal`, with the container id and never the values | `--reveal-env` |

:::caution
`--reveal-env` prints passwords and tokens that the container holds in
plain text on your terminal. Do not run it in a recorded session or pipe it
into a file others can read.
:::

**Examples**

```sh
# A container's image, state, mounts and variable names
forge docker inspect <node-name> web-test

# Include the environment values, as JSON
forge -o json docker inspect <node-name> web-test --reveal-env
```

**Output**

The answer `{job_id, status, result}` as a key/value list; `-o json` prints
it in the `result` envelope. `result` is the container's inspect data, with
`env` added when you pass `--reveal-env`. When the node cannot read the
container (no such container, Docker stopped, node not connected, no answer
within 25 seconds), `status` is `failed` and `error` says why; the exit code
is still `0`. `job_id` is `null`, because reading a container creates no job.

With `--reveal-env` the command runs as an `agent.command` job and `job_id`
names it. When the node does not answer within 25 seconds, `status` is
`running`: follow the job with [`forge jobs get`](/docs/reference/cli/jobs/).

Exit codes: `0` answered (check `status`); `2` an invalid container id; `3`
not signed in; `4` no `server.manage`, or no `container.inspect_env` with
`--reveal-env`; `5` `--reveal-env` needs an MFA-verified session; `6` no
such node; `7` the node's agent cannot return environment values
(`agent_update_required`).

## Images, volumes and networks

Typed commands for a node's Docker resources (see
[Docker resources](/docs/guides/docker-resources/)). Reads (lists,
`inspect`, disk usage, events) need `server.manage` on the node. Changes need
`docker.image.manage`, `docker.volume.manage` or `docker.network.manage` on
the node, except `image push`, which needs `registry.manage` on the node
because it uses the workspace's stored registry credentials. Pulls of private images use the credentials of a
registry added with `forge registries add`; pushes go only to a registry
that allows them. Slow operations (pull, push) start a job: add `--wait`.

### forge docker images

A node's images

**Synopsis**

```text
forge docker images [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |

```sh
# Images on a node
forge docker images <node-name>
```

### forge docker volumes

A node's volumes

**Synopsis**

```text
forge docker volumes [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |

```sh
# Volumes on a node
forge docker volumes <node-name>
```

### forge docker networks

A node's networks

**Synopsis**

```text
forge docker networks [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |

```sh
# Networks on a node
forge docker networks <node-name>
```

### forge docker disk-usage

Space used by images, containers, volumes and build cache

**Synopsis**

```text
forge docker disk-usage [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |

```sh
# Disk used by images, containers, volumes and build cache
forge docker disk-usage <node-name>
```

### forge docker events

Recent Docker events on a node

**Synopsis**

```text
forge docker events [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `--since-secs` | integer | `300` | no | How far back (seconds, at most one day) | - |
| `--event` | list | - | no | Only these actions. Repeat the flag or separate them with commas. `health_status` matches every health result | `--event start,die,health_status` |
| `--container` | string | - | no | Only this container: its full name, the name of its service, or at least the first 4 characters of its id. A service name matches every copy of the service on the node. When nothing matches, the command says so on stderr | `--container shop` |

```sh
# Docker events from the last ten minutes
forge docker events <node-name> --since-secs 600

# When a container started, died or changed health in the last hour
forge docker events <node-name> --since-secs 3600 \
  --event start,die,health_status --container <container-name>
```

Prints up to 1000 events, newest first. The table shows the time as a date;
`-o json` keeps Docker's Unix seconds. `SIGNAL` is the signal of a `kill` and
`EXIT` the exit code of a `die`; older agents do not report them. Commands run in a container
(`exec_create`, `exec_start`, `exec_die`) are left out: command health checks
make three of them each time. See
[how far back events go](/docs/guides/docker-resources/#8-read-events-and-disk-use).

### forge docker image inspect

An image's configuration and layers

**Synopsis**

```text
forge docker image inspect [OPTIONS] <NODE> <IMAGE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<image>` | string | - | yes | Image reference or id | - |

```sh
# Details of one image
forge docker image inspect <node-name> nginx:1.27
```

### forge docker image history

The layers an image was built from

**Synopsis**

```text
forge docker image history [OPTIONS] <NODE> <IMAGE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<image>` | string | - | yes | Image reference or id | - |

```sh
# The layers of one image
forge docker image history <node-name> nginx:1.27
```

### forge docker image pull

Pull an image; private registries use the credentials added in Forge

**Synopsis**

```text
forge docker image pull [OPTIONS] <NODE> <IMAGE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<image>` | string | - | yes | Image reference or id | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

```sh
# Pull an image and wait for it
forge docker image pull <node-name> nginx:1.27 --wait
```

### forge docker image push

Push an image to a registry added in Forge with pushes allowed. Needs
`registry.manage` on the node.

**Synopsis**

```text
forge docker image push [OPTIONS] <NODE> <IMAGE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<image>` | string | - | yes | Image reference or id | - |
| `--wait` | flag | - | no | Wait for the job to finish (exit 10 when it fails) | - |
| `--timeout` | integer | `900` | no | Seconds `--wait` waits | - |

```sh
# Push an image to its registry
forge docker image push <node-name> registry.example.com/team/api:1.4 --wait
```

### forge docker image tag

Tag an image as `repo:tag`

**Synopsis**

```text
forge docker image tag [OPTIONS] <NODE> <IMAGE> <REPO> <TAG>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<image>` | string | - | yes | Image reference or id | - |
| `<repo>` | string | - | yes | Target repository | - |
| `<tag>` | string | - | yes | Target tag | - |

```sh
# Tag an image for a private registry
forge docker image tag <node-name> api:1.4 registry.example.com/team/api 1.4
```

### forge docker image remove

Remove an image. Type the image as you gave it to confirm; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge docker image remove [OPTIONS] <NODE> <IMAGE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<image>` | string | - | yes | Image reference or id | - |
| `--force` | flag | - | no | Force the operation | - |

```sh
# Remove an image
forge docker image remove <node-name> nginx:1.25
# Force the removal
forge docker image remove <node-name> nginx:1.25 --force
```

### forge docker image prune

Remove dangling images (`--all`: every unused image). Type the node as you gave it to confirm; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge docker image prune [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `--all` | flag | - | no | Every unused image, not only dangling ones | - |

```sh
# Remove dangling images
forge docker image prune <node-name>
# Remove every image no container uses
forge docker image prune <node-name> --all
```

### forge docker volume inspect

A volume's driver, mount point and labels

**Synopsis**

```text
forge docker volume inspect [OPTIONS] <NODE> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<name>` | string | - | yes | Name | - |

```sh
# Details of one volume
forge docker volume inspect <node-name> app-data
```

### forge docker volume create

Create a named volume

**Synopsis**

```text
forge docker volume create [OPTIONS] <NODE> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<name>` | string | - | yes | Name | - |
| `--label` | flag | - | no | <KEY=VALUE> | - |
| `--nfs-server` | string | - | no | NFS server IP address (needs `--nfs-path`) | `192.0.2.20` |
| `--nfs-path` | string | - | no | The NFS export | `/exports/data` |
| `--nfs-version` | string | `4` | no | `3`, `4`, `4.1` or `4.2` | `4.1` |
| `--cifs-server` | string | - | no | CIFS/SMB server (needs `--cifs-share`) | `files.example` |
| `--cifs-share` | string | - | no | Share name | `media` |
| `--cifs-user` | string | - | no | User name (guest when empty) | `svc` |
| `--cifs-password-file` | path | - | no | File with the password; `-` reads standard input | `pw.txt` |
| `--read-only` | flag | - | no | Mount the share read-only | - |

```sh
# A local volume with a label
forge docker volume create <node-name> app-data --label team=web
# An NFS volume
forge docker volume create <node-name> shared --nfs-server 192.0.2.20 --nfs-path /exports/shared
# A CIFS volume, password from standard input
printf '%s' "$CIFS_PASSWORD" | forge docker volume create <node-name> files --cifs-server 192.0.2.21 --cifs-share files --cifs-user <user> --cifs-password-file -
```

The share options cannot contain `,`, `=`, spaces or quotes. Docker keeps a
CIFS password in the volume's options on that node, readable by anyone with
Docker access there.

### forge docker volume remove

Remove a volume and its data. Type the volume name to confirm; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge docker volume remove [OPTIONS] <NODE> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<name>` | string | - | yes | Name | - |
| `--force` | flag | - | no | Force the operation | - |

```sh
# Remove a volume
forge docker volume remove <node-name> app-data
```

### forge docker volume prune

Remove unused volumes and their data. Type the node as you gave it to confirm; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge docker volume prune [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |

```sh
# Remove volumes no container uses
forge docker volume prune <node-name>
```

### forge docker network inspect

A network's configuration and attached containers

**Synopsis**

```text
forge docker network inspect [OPTIONS] <NODE> <NETWORK>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<network>` | string | - | yes | Network id or name | - |

```sh
# Details of one network
forge docker network inspect <node-name> app-net
```

### forge docker network create

Create a bridge or overlay network

**Synopsis**

```text
forge docker network create [OPTIONS] <NODE> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<name>` | string | - | yes | Name | - |
| `--driver` | enum: bridge \| overlay | `bridge` | no |  | - |
| `--subnet` | string | - | no | Subnet (CIDR) | - |
| `--gateway` | string | - | no | Gateway address | - |
| `--internal` | flag | - | no | No outside access | - |
| `--attachable` | flag | - | no | Standalone containers may join (overlay) | - |
| `--label` | flag | - | no | <KEY=VALUE> | - |

```sh
# A bridge network with a fixed subnet
forge docker network create <node-name> app-net --subnet 10.30.0.0/24 --gateway 10.30.0.1
# An internal network with no outside access
forge docker network create <node-name> db-net --internal
```

### forge docker network remove

Remove a network. Type the network as you gave it to confirm; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge docker network remove [OPTIONS] <NODE> <NETWORK>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<network>` | string | - | yes | Network id or name | - |

```sh
# Remove a network
forge docker network remove <node-name> app-net
```

### forge docker network connect

Attach a container to a network

**Synopsis**

```text
forge docker network connect [OPTIONS] <NODE> <NETWORK> <CONTAINER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<network>` | string | - | yes | Network id or name | - |
| `<container>` | string | - | yes | Container id or name | - |

```sh
# Attach a container to a network
forge docker network connect <node-name> app-net <container>
```

### forge docker network disconnect

Detach a container from a network

**Synopsis**

```text
forge docker network disconnect [OPTIONS] <NODE> <NETWORK> <CONTAINER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |
| `<network>` | string | - | yes | Network id or name | - |
| `<container>` | string | - | yes | Container id or name | - |
| `--force` | flag | - | no | Force the operation | - |

```sh
# Detach a container from a network
forge docker network disconnect <node-name> app-net <container>
```

### forge docker network prune

Remove unused networks. Type the node as you gave it to confirm; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Synopsis**

```text
forge docker network prune [OPTIONS] <NODE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | string | - | yes | Node id, host name or name | - |

```sh
# Remove networks no container uses
forge docker network prune <node-name>
```

