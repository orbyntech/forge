---
title: forge registries
description: Add, list, update, test and remove the container registries whose stored credentials nodes use to pull and push images.
sidebar:
  order: 9
---

`forge registries` manages the workspace's container registries (see
[Registries](/docs/guides/registries/)). Credentials are sealed on the
server, never shown again and read only from stdin. Changes need
`registry.manage` with MFA. Every command takes the
[global flags](/docs/reference/cli/#global-flags).

```sh
printf %s "$GHCR_TOKEN" | forge registries add ghcr --kind ghcr --host ghcr.io --username <user> --secret-stdin
```

### forge registries list

Registries of the workspace (credentials are never shown)

**Synopsis**

```text
forge registries list [OPTIONS]
```

**Examples**

```sh
# Registries you can see
forge registries list
```

The table has the columns `ID`, `NAME`, `KIND`, `HOST`, `USER`, `PUSH`,
`LAST CHECK` (the status of the last [`forge registries test`](#forge-registries-test)
or console check, `-` before the first) and `CHECKED` (when it ran).

### forge registries add

Add a registry: `printf %s "$TOKEN" | forge registries add ghcr --kind ghcr --host ghcr.io --username me --secret-stdin`

**Synopsis**

```text
forge registries add [OPTIONS] --kind <KIND> --host <HOST> --username <USERNAME> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<name>` | string | - | yes | Name | - |
| `--kind` | enum: docker-hub \| ghcr \| gitlab \| ecr \| custom | - | no | docker-hub, ghcr, gitlab, ecr or custom (required) | - |
| `--host` | string | - | no | `host[:port]`, e.g. `ghcr.io` | - |
| `--username` | string | - | no | User name (required) | - |
| `--secret-stdin` | flag | - | no | Read the password or token from stdin (never from a flag) | - |
| `--allow-push` | flag | - | no | Images may be pushed to it | - |

**Examples**

```sh
# Add GitHub Container Registry; the token is read from stdin
printf %s "$GHCR_TOKEN" | forge registries add ghcr --kind ghcr --host ghcr.io --username <user> --secret-stdin
# A self-hosted registry Forge may also push to
printf %s "$REGISTRY_PASSWORD" | forge registries add internal --kind custom --host registry.example.com --username <user> --secret-stdin --allow-push
```

### forge registries update

Replace a registry's settings; without `--secret-stdin` the stored secret stays (only while host, kind and user name stay the same)

**Synopsis**

```text
forge registries update [OPTIONS] --kind <KIND> --host <HOST> --username <USERNAME> <REGISTRY> <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<registry>` | string | - | yes | Registry id or name | - |
| `<name>` | string | - | yes | Name | - |
| `--kind` | enum: docker-hub \| ghcr \| gitlab \| ecr \| custom | - | no | docker-hub, ghcr, gitlab, ecr or custom (required) | - |
| `--host` | string | - | no | `host[:port]`, e.g. `ghcr.io` | - |
| `--username` | string | - | no | User name (required) | - |
| `--secret-stdin` | flag | - | no | Read the password or token from stdin (never from a flag) | - |
| `--allow-push` | flag | - | no | Images may be pushed to it | - |

**Examples**

```sh
# Rotate the stored secret; the new token is read from stdin
printf %s "$GHCR_TOKEN" | forge registries update <registry> ghcr --kind ghcr --host ghcr.io --username <user> --secret-stdin
```

### forge registries test

Signs in to a registry from the server with its stored credentials and
records the outcome, which `forge registries list` then shows under
`LAST CHECK` and `CHECKED`. The secret never leaves the server. Uses
`POST /api/v1/registries/{id}/test`. Needs `registry.manage` (MFA). Audited as `registry.test`. The CLI prints
the outcome either way and exits `1` when the sign-in failed, so a script can
use it as a check.

**Synopsis**

```text
forge registries test [OPTIONS] <REGISTRY>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<registry>` | string | - | yes | Registry id or name | `ghcr` |

**Examples**

```sh
# Check that the stored GHCR token still works
forge registries test ghcr

# Fail a CI step when the credentials stopped working
forge registries test internal >/dev/null || echo "registry credentials need rotating"
```

**Output**

```text
$ forge registries test ghcr
checked_at  2026-12-13 10:02:41
message     signed in
ok          true
status      ok
```

```json
$ forge -o json registries test internal
{
  "result": {
    "checked_at": 1797156161000,
    "message": "401 Unauthorized: incorrect username or password",
    "ok": false,
    "status": "unauthorized"
  },
  "schema": "forge.cli/v1"
}
```

When `ok` is `false` the CLI then prints
`registry check: <status>: <message>` with the error code
`registry_check_failed`. Shape from the API types; not captured on a live
system.

Exit codes: `0` the sign-in worked; `1` it failed (`registry_check_failed`);
`3` not signed in; `4` permission denied; `6` no such registry; `9` server
unreachable.

### forge registries remove

Remove a registry and its stored credentials

**Synopsis**

```text
forge registries remove [OPTIONS] <REGISTRY>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<registry>` | string | - | yes | Registry id or name | - |
| `--yes` | flag | - | no | Skip the confirmation prompt | - |

**Examples**

```sh
# Remove a registry without prompting
forge registries remove <registry> --yes
```

