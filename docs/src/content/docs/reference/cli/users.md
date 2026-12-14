---
title: forge users
description: List Forge accounts, create local accounts with a password from stdin, disable, enable and delete accounts, and remove a user's passkeys after a lost device.
sidebar:
  order: 12
---

`forge users` manages the people who can sign in to Forge. To give an account
a role, use [`forge access`](/docs/reference/cli/access/); for the full workflow,
see [Roles and access](/docs/guides/roles-and-access/). Every command takes the
[global flags](/docs/reference/cli/#global-flags).

## Commands

| Command | What it does |
| --- | --- |
| [`forge users list`](#forge-users-list) | Lists every account |
| [`forge users create`](#forge-users-create) | Creates a local account; the password comes from stdin |
| [`forge users reset-passkeys`](#forge-users-reset-passkeys) | Removes all passkeys of a user who lost a device |
| [`forge users disable`](#forge-users-disable) | Disables an account; its sessions and API keys stop working at once |
| [`forge users enable`](#forge-users-enable) | Enables a disabled account again |
| [`forge users delete`](#forge-users-delete) | Deletes an account |

### forge users list

Lists every account in Forge. Needs `user.manage` on the platform, which
platform administrators hold.

**Synopsis**

```text
forge users list
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--limit <N>` | integer | `50` | no | Rows per page. `0` prints every row | `--limit 100` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print. The footer under the table says which page comes next | `--page 2` |
| `--all` | flag | off | no | Every row on one page (same as `--limit 0`). Cannot be combined with `--page` | `--all` |

**Examples**

```sh
# Every account, as a table
forge users list
# Usernames of disabled accounts, for a script
forge -o json users list | jq -r '.result[] | select(.disabled) | .username'
```

**Output**

```text
$ forge users list
ID                                    USERNAME  EMAIL  NAME           DISABLED  LAST ACTIVE
01900000-0000-7000-8000-000000000003  admin     -      Administrator  false     2026-12-13 09:58:12
```

```json
$ forge -o json users list
{
  "result": [
    {
      "created_at": 1794554225243,
      "disabled": false,
      "display_name": "Administrator",
      "email": null,
      "id": "01900000-0000-7000-8000-000000000003",
      "last_active": 1797155892000,
      "oidc_subject": null,
      "username": "admin"
    }
  ],
  "schema": "forge.cli/v1"
}
```

`created_at` and `last_active` are in epoch milliseconds. `last_active` is
the last time any of the user's sessions was used, `null` (`-` in the table)
when they never signed in. `oidc_subject` is set for accounts that
sign in through [SSO](/docs/guides/sso-oidc/).

Exit codes:

- `0`: success.
- `3`: not signed in.
- `4`: you lack `user.manage` on the platform.

**See also**: [`forge users create`](#forge-users-create),
[`forge access list`](/docs/reference/cli/access/#forge-access-list),
[Roles and access](/docs/guides/roles-and-access/).

### forge users create

Creates a local account with a password. Needs `user.manage` on the platform.
The new account has no roles until you grant one with
[`forge access grant`](/docs/reference/cli/access/#forge-access-grant).

The CLI reads the initial password from stdin, never from a flag, so it does
not end up in shell history or the process list. One trailing newline is
removed. When stdin is a terminal, the command refuses to run.

**Synopsis**

```text
forge users create [OPTIONS] --password-stdin <USERNAME>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<username>` | string | — | yes | Sign-in name: 3–64 characters, lowercase letters, digits, `.`, `_` or `-`, starting with a letter or digit. Stored in lowercase | `alice` |
| `--email <EMAIL>` | string | none | no | Email address, a second sign-in name. Must be unique | `--email alice@example.com` |
| `--display-name <DISPLAY_NAME>` | string | `""` | no | Name shown in the console. When empty, Forge uses the username | `--display-name "Alice Example"` |
| `--password-stdin` | flag | — | yes | Read the initial password from stdin. At least 12 characters | `--password-stdin < alice.pw` |

**Examples**

```sh
# Create an account with the password from a file
forge users create alice --password-stdin < alice.pw
# Create an account with an email and display name; the password comes from an environment variable
printf '%s' "$ALICE_PASSWORD" | forge users create alice --email alice@example.com --display-name "Alice Example" --password-stdin
```

**Output**

The command prints the new account. Shape from the server's schema; not
captured on a live system.

```json
$ forge -o json users create alice --email alice@example.com --password-stdin < alice.pw
{
  "result": {
    "created_at": 1794554225243,
    "disabled": false,
    "display_name": "alice",
    "email": "alice@example.com",
    "id": "<user-id>",
    "oidc_subject": null,
    "username": "alice"
  },
  "schema": "forge.cli/v1"
}
```

Without `-o json`, the same object prints as a key/value list.

Exit codes:

- `0`: the account was created.
- `2`: stdin is a terminal or empty, the password is shorter than 12
  characters, the username or email is invalid, or the username or email is
  already in use.
- `3`: not signed in.
- `4`: you lack `user.manage` on the platform.

**See also**: [`forge access grant`](/docs/reference/cli/access/#forge-access-grant),
[Roles and access](/docs/guides/roles-and-access/).

### forge users reset-passkeys

Removes every passkey of a user, for example after they lost the device that
held them. It also ends all of that user's sessions, since a session may come
from a stolen passkey. Needs `user.manage` on the platform and an MFA-verified
session (step-up). The command asks for confirmation first.

**Synopsis**

```text
forge users reset-passkeys [OPTIONS] <USER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<user>` | username, email or id | — | yes | The user whose passkeys to remove. A name must match exactly one account | `alice` |
| `--yes` | flag | off | no | Skip the confirmation prompt. Required with `--non-interactive` | `--yes` |

**Examples**

```sh
# Remove alice's passkeys after a prompt
forge users reset-passkeys alice
# The same in a script, after an MFA step-up
forge auth step-up
forge users reset-passkeys alice@example.com --yes --non-interactive
```

**Output**

The command prints how many passkeys it removed. Shape from the server's
schema; not captured on a live system.

```json
$ forge -o json users reset-passkeys alice --yes
{
  "result": { "removed": 2 },
  "schema": "forge.cli/v1"
}
```

Exit codes:

- `0`: the passkeys were removed (`removed` can be `0`).
- `1`: you answered anything but `yes` at the prompt.
- `2`: the name matches more than one account, or `--yes` is missing without a
  terminal.
- `3`: not signed in.
- `4`: you lack `user.manage` on the platform.
- `5`: the action needs an MFA-verified session (`step_up_required`). In a
  terminal the CLI asks for a one-time code and retries; with
  `--non-interactive` or `FORGE_TOKEN`, run `forge auth step-up` first.
- `6`: no such user.

:::caution
The user can no longer sign in with a passkey. Make sure they have another way
in, such as a password and an authenticator app, before you run this.
:::

**See also**: [Passkeys: an administrator removes someone's passkeys](/docs/guides/passkeys/#an-administrator-removes-someones-passkeys),
[`forge auth`](/docs/reference/cli/auth/).

### forge users disable

Disables an account. The user can no longer sign in, and their sessions and
API keys stop working at once. Every action of the account is refused from
then on, including the next step of their running jobs, their SFTP access
and the tokens of service accounts they own; their queued and running jobs
are cancelled and the SFTP access they own is revoked. Uses
`PATCH /api/v1/users/{id}` with `{"disabled": true}`. Asks first unless you
pass `--yes`. Needs `user.manage` on the platform and an MFA-verified
sign-in (run `forge auth step-up` first where MFA is required). You cannot
disable yourself or the last enabled platform administrator. Their API keys
are deleted. Audited as `user.disable`, with the number of jobs cancelled
and SFTP grants revoked.

**Synopsis**

```text
forge users disable [OPTIONS] <USER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<user>` | username, email or id | — | yes | The account to disable. A name must match exactly one account | `alice` |
| `--yes` | flag | off | no | Skip the confirmation prompt. Required with `--non-interactive` | `--yes` |

**Examples**

```sh
# Disable an account after a prompt
forge users disable alice

# In an offboarding script
forge users disable alice@example.com --yes --non-interactive
```

**Output**

```text
$ forge users disable alice --yes
created_at    2026-11-02 08:15:03
disabled      true
display_name  Alice
email         alice@example.com
id            01900000-0000-7000-8000-000000000031
last_active   2026-12-12 17:40:55
oidc_subject  -
username      alice
```

With `-o json`, `result` has the shape of one element of
[`forge users list`](#forge-users-list). Shape from the API types; not
captured on a live system.

Exit codes: `0` disabled; `1` you did not confirm; `2` the name matches more
than one account, `--yes` is missing without a terminal, or the account is
yours or the last platform administrator; `3` not signed in; `4` you lack
`user.manage`; `6` no such user.

**See also**: [`forge users enable`](#forge-users-enable),
[`forge sessions list`](/docs/reference/cli/sessions/#forge-sessions-list).

### forge users enable

Enables a disabled account again. The user can sign in, but the API keys
that were revoked when the account was disabled stay revoked. Uses
`PATCH /api/v1/users/{id}` with `{"disabled": false}`. It does not ask
first. Needs `user.manage` on the platform. Audited as `user.enable`.

**Synopsis**

```text
forge users enable [OPTIONS] <USER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<user>` | username, email or id | — | yes | The account to enable | `alice` |

**Examples**

```sh
# Let alice sign in again
forge users enable alice
```

**Output**

The account, as under [`forge users disable`](#forge-users-disable), with
`disabled` set to `false`.

Exit codes: `0` enabled; `2` the name matches more than one account; `3`
not signed in; `4` you lack `user.manage`; `6` no such user.

**See also**: [`forge users disable`](#forge-users-disable),
[`forge api-keys create`](/docs/reference/cli/api-keys/#forge-api-keys-create).

### forge users delete

Deletes an account. Its sessions and API keys stop working; audit records
keep the user id. Uses `DELETE /api/v1/users/{id}`.
Asks first unless you pass `--yes`. Needs `user.manage` on the platform and
an MFA-verified session (step-up). You cannot delete yourself or the last
enabled platform administrator, nor a user who owns service accounts, holds
access profile assignments or is in an access group (`409`). Audited as
`user.delete`.

**Synopsis**

```text
forge users delete [OPTIONS] <USER>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<user>` | username, email or id | — | yes | The account to delete. A name must match exactly one account | `alice` |
| `--yes` | flag | off | no | Skip the confirmation prompt. Required with `--non-interactive` | `--yes` |

**Examples**

```sh
# Delete an account after a prompt
forge users delete alice

# The same in a script, after an MFA step-up
forge auth step-up
forge users delete alice@example.com --yes --non-interactive
```

**Output**

```json
$ forge -o json users delete alice --yes
{
  "result": {
    "deleted": "01900000-0000-7000-8000-000000000031",
    "user": "alice"
  },
  "schema": "forge.cli/v1"
}
```

`user` is what you typed; `deleted` is the account's id. Shape from the CLI
source; not captured on a live system.

Exit codes: `0` deleted; `1` you did not confirm; `2` the name matches more
than one account, `--yes` is missing without a terminal, or the account is
yours or the last platform administrator; `3` not signed in; `4` you lack
`user.manage`; `5` the action needs an MFA-verified session
(`step_up_required`); `6` no such user.

:::caution
Deleting cannot be undone. To stop someone signing in but keep the account,
use [`forge users disable`](#forge-users-disable).
:::

**See also**: [`forge users disable`](#forge-users-disable),
[`forge auth step-up`](/docs/reference/cli/auth/#forge-auth-step-up).
