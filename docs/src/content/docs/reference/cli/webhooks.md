---
title: forge webhooks
description: Create, rotate and inspect deploy webhooks that let CI/CD redeploy a service or stack.
sidebar:
  order: 9
---

`forge webhooks` manages deploy webhooks (see
[Deploy webhooks](/docs/guides/deploy-webhooks/)). The URL and signing
secret are printed once, at creation and rotation. Changes need
`webhook.manage` with MFA. Every command takes the
[global flags](/docs/reference/cli/#global-flags).

```sh
forge webhooks create ci --service web --signature github --tag-pattern 'v*'
```

A stack webhook's tag is written to the stack's sealed `.env` as
`FORGE_TAG`, so the compose file must use it (`image: <repo>:${FORGE_TAG}`);
see [Deploy a tag to a stack](/docs/guides/deploy-webhooks/#deploy-a-tag-to-a-stack).

### forge webhooks list

Deploy webhooks of the workspace. The `RUN AS` column shows the service
account deliveries run as, or `creator`.

**Synopsis**

```text
forge webhooks list [OPTIONS]
```

**Examples**

```sh
# Webhooks you can see
forge webhooks list
```

### forge webhooks create

Create one; its URL and signing secret are printed once

**Synopsis**

```text
forge webhooks create [OPTIONS] <NAME>
forge webhooks create [OPTIONS] --name <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<name>` | string | - | yes, unless `--name` is given | The webhook's name | `gh-release` |
| `--name <NAME>` | string | - | no | The webhook's name, instead of the positional `<name>`. Not both | `--name gh-release` |
| `--service` | string | - | one of `--service` and `--stack` | Redeploy this service (id or name). Not with `--stack` | `--service web` |
| `--stack` | string | - | one of `--service` and `--stack` | Redeploy this compose stack (id). Not with `--service` | `--stack <stack-id>` |
| `--signature` | string | `none` | no | none, github, gitlab or forge | - |
| `--tag-pattern` | string | - | no | Tags a delivery may deploy (`v*`); needs a signature | - |
| `--disabled` | flag | - | no | Create or keep it disabled | - |
| `--run-as` | `<service-account>` or `new` | you | no | Run deliveries as this service account (id, `svc-<name>` or `<name>`), or `new` for one made for this webhook that may deploy only its target (see [Who a delivery runs as](/docs/guides/deploy-webhooks/#who-a-delivery-runs-as)). Needs `access.manage` | `--run-as new` |

**Examples**

```sh
# A GitHub-signed webhook that deploys only release tags
forge webhooks create gh-release --service <service> --signature github --tag-pattern 'v*'
# Create it disabled
forge webhooks create staging-hook --service <service> --disabled
# The name as a flag, like the other create commands
forge webhooks create --name ci --service <service> --signature forge
# A stack webhook whose deliveries set FORGE_TAG
forge webhooks create --name stack-release --stack <stack-id> --signature forge --tag-pattern 'v*'
# Run deliveries as a new service account that may deploy only this service
forge webhooks create ci --service <service> --signature forge --run-as new
# Run deliveries as an existing service account
forge webhooks create ci --service <service> --signature forge --run-as svc-ci
```

Exactly one of `--service` and `--stack` is required; giving both or
neither is a usage error (exit 2).

### forge webhooks update

Change a webhook's name, target, signature or tag pattern

**Synopsis**

```text
forge webhooks update [OPTIONS] <WEBHOOK> <NAME>
forge webhooks update [OPTIONS] <WEBHOOK> --name <NAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<webhook>` | string | - | yes | Webhook id or name | - |
| `<name>` | string | - | yes, unless `--name` is given | The webhook's name | `gh-release` |
| `--name <NAME>` | string | - | no | The webhook's name, instead of the positional `<name>`. Not both | `--name gh-release` |
| `--service` | string | - | one of `--service` and `--stack` | Redeploy this service (id or name). Not with `--stack` | `--service web` |
| `--stack` | string | - | one of `--service` and `--stack` | Redeploy this compose stack (id). Not with `--service` | `--stack <stack-id>` |
| `--signature` | string | `none` | no | none, github, gitlab or forge | - |
| `--tag-pattern` | string | - | no | Tags a delivery may deploy (`v*`); needs a signature | - |
| `--disabled` | flag | - | no | Create or keep it disabled | - |
| `--run-as` | `<service-account>` or `new` | you | no | Run deliveries as this service account (id, `svc-<name>` or `<name>`), or `new` for one made for this webhook that may deploy only its target (see [Who a delivery runs as](/docs/guides/deploy-webhooks/#who-a-delivery-runs-as)). Needs `access.manage` | `--run-as new` |

**Examples**

```sh
# Change the signature and tag pattern
forge webhooks update <webhook> gh-release --service <service> --signature github --tag-pattern 'v*'
# Disable a webhook
forge webhooks update <webhook> gh-release --service <service> --disabled
# Rename it with --name
forge webhooks update <webhook> --name gh-release-v2 --service <service> --signature github --tag-pattern 'v*'
# Keep it running as its service account (leaving out --run-as sets it back to you)
forge webhooks update <webhook> gh-release --service <service> --signature github --run-as svc-ci
```

`update` sends the whole webhook again: a flag you leave out takes its
default, so leaving out `--tag-pattern` clears the pattern and leaving out
`--run-as` makes deliveries run as you.

### forge webhooks delete

Delete a webhook; its URL stops working

**Synopsis**

```text
forge webhooks delete [OPTIONS] <WEBHOOK>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<webhook>` | string | - | yes | Webhook id or name | - |

Asks you to type the webhook's name, as you gave it, at the terminal; `--yes`
cannot skip it (see [Deletes need a typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)).

**Examples**

```sh
# Delete a webhook (type its name when asked)
forge webhooks delete gh-release
```

### forge webhooks rotate

New URL and secret; the old ones stop working at once

**Synopsis**

```text
forge webhooks rotate [OPTIONS] <WEBHOOK>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<webhook>` | string | - | yes | Webhook id or name | - |
| `--yes` | flag | - | no | Skip the confirmation prompt | - |

**Examples**

```sh
# Issue a new URL and secret; the old ones stop working
forge webhooks rotate <webhook> --yes
```

### forge webhooks deliveries

Recent deliveries and their outcome

**Synopsis**

```text
forge webhooks deliveries [OPTIONS] <WEBHOOK>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<webhook>` | string | - | yes | Webhook id or name | - |

**Examples**

```sh
# Recent deliveries of a webhook
forge webhooks deliveries <webhook>
```

