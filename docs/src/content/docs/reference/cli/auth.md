---
title: forge auth
description: Sign the forge CLI in and out, verify a one-time code for MFA-protected actions, show who you are signed in as, and list or sign out your sessions.
sidebar:
  order: 2
---

These commands sign the CLI in to the current [context](/docs/reference/cli/contexts/),
step the session up to MFA-verified, and sign it out. For sign-in on a machine
without a browser, see
[Sign in to the CLI on a server or over SSH](/docs/guides/cli-headless-login/); for
MFA and step-up, see [Multi-factor authentication](/docs/guides/mfa/). Every
command takes the [global flags](/docs/reference/cli/#global-flags).

## Commands

| Command | What it does |
| --- | --- |
| [`forge auth login`](#forge-auth-login) | Sign in with your browser, from another device with `--device`, or with a password on standard input |
| [`forge auth step-up`](#forge-auth-step-up) | Verify a one-time code, or a passkey in the browser, so this context may run MFA-protected actions |
| [`forge auth logout`](#forge-auth-logout) | Revoke the session on the server and forget it locally |
| [`forge auth status`](#forge-auth-status) | Show whether a login is stored |
| [`forge auth whoami`](#forge-auth-whoami) | Show the signed-in user, roles and MFA state |
| [`forge auth sessions list`](#forge-auth-sessions-list) | List your browser and app sessions on the server |
| [`forge auth sessions revoke`](#forge-auth-sessions-revoke) | Sign one of your sessions out |

### forge auth login

Signs in to the current context and stores the login in the OS credential
store, or in an owner-only file where none is available (see
[Where the CLI keeps its session](/docs/reference/cli/#where-the-cli-keeps-its-session)).
It needs no permission, but it needs a context: add one first with
[`forge contexts add`](/docs/reference/cli/contexts/#forge-contexts-add).

By default the CLI opens your browser on the same machine and receives the
result on a local port (`127.0.0.1`), with OAuth authorization code and PKCE.
Password, MFA, passkeys and SSO happen in the browser. With `--device`, it
prints a URL (`<public_url>/device`) and an 8-letter code such as
`BCDF-GHJK`, then waits while you approve the code in the console on any
device. A device sign-in gets the MFA state of the browser session that
approves it.

With `--username` and `--password-stdin`, the CLI signs in without a browser
or a person, for scripts and first-run setup. It reads the password from the
first line of standard input, which must be a pipe or a file, never a
terminal. It solves the server's login proof of work itself (SHA-256 with
leading zero bits, the same challenge the console solves), signs in, and
trades that sign-in for the same token pair the browser flow stores. The short
browser session it used is signed out at the end. For an account with an
authenticator app, pass the 6-digit code with `--totp` or on the second line
of standard input with `--totp-stdin`; the sign-in is then MFA-verified. An
account with only passkeys cannot sign in this way; use the browser or
`--device`. `--non-interactive` does not block a password sign-in.

**Synopsis**

```text
forge auth login [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--timeout-secs` | integer (seconds) | `600` | no | How long to wait for the sign-in. With `--device`, the code's lifetime of 600 seconds also caps the wait | `--timeout-secs 120` |
| `--device` | flag | off | no | Sign in from another device. For SSH sessions and machines without a browser. Not with `--username` | `--device` |
| `--username` | string | none | with `--password-stdin` | Sign in headless as this user: a username or an email address. Needs `--password-stdin` | `--username admin` |
| `--password-stdin` | flag | off | with `--username` | Read the password from the first line of standard input. The line ending is removed; spaces are kept. A terminal is refused, because typing would echo the password | `--password-stdin < ~/.forge-pass` |
| `--totp` | string, 6 digits | none | no | One-time code from your authenticator app, for an account with MFA. Needs `--password-stdin`. Not with `--totp-stdin` | `--totp 123456` |
| `--totp-stdin` | flag | off | no | Read the one-time code from the second line of standard input. Needs `--password-stdin` | `--totp-stdin` |

:::caution
With `--device`, check that the code in the console matches the code in your
terminal before you approve it. Approving a code you did not start signs
someone else's CLI in as you.
:::

An account without a role can sign in. The command then says that it has no
access yet; an administrator has to give it one.

**Examples**

```sh
# Sign in with the browser on this machine
forge auth login

# Sign in over SSH: approve the printed code from your workstation's browser
forge auth login --device

# Sign in to a context other than the current one
forge -C prod auth login

# Sign in from a script: the password comes from a file only you can read
forge auth login --username admin --password-stdin < ~/.forge-pass

# The same with a secret manager, for an account with an authenticator app
printf '%s\n%s\n' "$(secret-tool lookup forge password)" "$(oathtool --totp -b "$SEED")" \
  | forge --non-interactive auth login --username admin --password-stdin --totp-stdin
```

:::caution
Never put the password in an argument or an environment variable: other
users on the machine can read process arguments, and shells keep history.
Pipe it from a file with mode `0600` or a secret manager. For long-running
automation, sign in once, then create an API key with
[`forge api-keys create`](/docs/reference/cli/api-keys/#forge-api-keys-create) and use it as
`FORGE_TOKEN`.
:::

**Output**

The CLI prints a `Signed in to …` line on stderr, with the user and where it
kept the token, then:

```json
{
  "context": "lab",
  "user": "admin",
  "instance_id": "01900000-0000-7000-8000-000000000001",
  "mfa": true
}
```

Shape from the CLI source; not captured on a live system. `instance_id` is the
server's workspace id. When the context already recorded a different one, the
CLI discards the new login and exits `7` (`instance_mismatch`): the URL now
points at a different deployment.

With `--password-stdin`, the output is the same. Captured on a local
development server (table output, the default on a terminal; MFA is off on
that server, so the session counts as verified):

```text
$ forge auth login --username admin --password-stdin < ~/.forge-pass
Signed in to `devlocal` as admin (token kept in the OS credential store).
context      devlocal
instance_id  01900000-0000-7000-8000-000000000001
mfa          yes
user         admin
```

A wrong password, and the refusal after repeated failures:

```text
$ echo "wrong" | forge auth login --username admin --password-stdin
error: invalid email or password [invalid_credentials]
$ forge auth login --username admin --password-stdin < ~/.forge-pass
error: after failed sign-ins the server asks for an image CAPTCHA, which needs a person: sign in with `forge auth login` (browser) or `--device`, or wait 15 minutes [captcha_required]
```

Exit codes:

- `0`: signed in.
- `2`: no context; `--non-interactive` without `--username`; no password on
  standard input, or standard input is a terminal; a code that is not 6
  digits; or the server sent a login challenge the CLI cannot solve.
- `3`: the device sign-in was denied; the username or password is wrong
  (`invalid_credentials`); the one-time code is wrong (`invalid_mfa`); or,
  after failed sign-ins, the server asks for the image CAPTCHA
  (`captcha_required`), which needs a person: use the browser or `--device`,
  or wait 15 minutes.
- `4`: the account is disabled, or it is a service account.
- `5`: the account has MFA and no code was given (`mfa_required`).
- `7`: the server is a different deployment than the context recorded
  (`instance_mismatch`).
- `8`: the wait ran out.
- `9`: the server is unreachable.

**See also**: [Sign in to the CLI on a server or over SSH](/docs/guides/cli-headless-login/),
[`forge auth step-up`](#forge-auth-step-up),
[`forge contexts add`](/docs/reference/cli/contexts/#forge-contexts-add).

### forge auth step-up

Verifies a one-time code from your authenticator app (TOTP), so the session
can run MFA-protected actions. With `--browser` it verifies you in your
browser instead, with a passkey or a code. It needs no permission, but it
needs a stored login from `forge auth login`.

**Synopsis**

```text
forge auth step-up [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--code` | string, 6 digits | prompt | no | The code from your authenticator app. Without it, the CLI asks on the terminal. With `--non-interactive` or no terminal, it fails with exit `5` (`step_up_required`) | `--code 123456` |
| `--browser` | flag | off | no | Verify in a browser on this machine. The CLI opens it (or prints the address), you select **Verify and continue** and confirm with a passkey or a code. Not with `--code` or `--non-interactive` | `--browser` |
| `--timeout-secs` | integer (seconds) | `600` | no | How long to wait for the browser. Only with `--browser` | `--timeout-secs 120` |

**Examples**

```sh
# Step up; the CLI asks for the code
forge auth step-up

# Step up with a passkey, in the browser
forge auth step-up --browser

# Step up in a script that has the code
forge --non-interactive auth step-up --code "$FORGE_OTP"
```

**Output**

```json
{
  "mfa": true
}
```

Shape from the CLI source; not captured on a live system.

A step-up replaces the session: the old access and refresh tokens stop
working, and the CLI stores the new pair. The refresh lifetime still counts
from the original sign-in. `--browser` is a new sign-in: its refresh
lifetime starts over, and the CLI ends the old session. The browser must be
signed in as the same person as the CLI, or nothing changes.

:::note
A `FORGE_TOKEN` (or `--token`) can never be stepped up. The server would
revoke it and answer with a new token pair that the CLI cannot keep, so the
CLI refuses with exit `2` (`step_up_needs_context`) before it asks for a code. Sign in with a context and run
`forge auth step-up` instead. API keys cannot be stepped up either.
:::

**Automatic step-up.** When any command gets a `step_up_required` answer and
the CLI runs on a terminal with a stored login, it prints `This action needs
multi-factor authentication`, asks for a 6-digit code, steps up and retries
the request once. It never asks with `--non-interactive`, when stdin is not a
terminal, or with `FORGE_TOKEN`: the command exits with `5`. Run
`forge auth step-up` first in scripts that need MFA.

The automatic step-up asks for a code only. With a passkey, run
`forge auth step-up --browser` on a machine with a browser: the browser
returns to the CLI on that same machine. Ten wrong codes lock step-up for
the account until 15 minutes after the first failure have passed.

Exit codes:

- `0`: the session is MFA-verified.
- `1`: too many wrong codes (`throttled`).
- `2`: `--browser` with `--non-interactive`, `FORGE_TOKEN` or `--token` is set (`step_up_needs_context`), the account has no
  authenticator app, or the prompted code does not have 6 digits.
- `3`: the code is wrong (`invalid_mfa`), or you are not signed in.
- `5`: no code and no terminal to ask on (`step_up_required`).

**See also**: [Multi-factor authentication](/docs/guides/mfa/),
[Run MFA-protected actions](/docs/guides/cli-headless-login/#run-mfa-protected-actions),
[`forge auth whoami`](#forge-auth-whoami).

### forge auth logout

Revokes the session on the server and deletes the stored login for the
context. The context stays; sign in again with `forge auth login`. It needs no
permission.

**Synopsis**

```text
forge auth logout [OPTIONS]
```

**Arguments and flags**

This command takes no arguments.

**Examples**

```sh
# Sign out of the current context
forge auth logout

# Sign out of another context
forge -C prod auth logout
```

**Output**

```json
{
  "context": "lab",
  "server_session_revoked": true
}
```

Shape from the CLI source; not captured on a live system.
`server_session_revoked` is `false` when no login was stored or the server was
unreachable. The CLI deletes the local login in both cases.

Exit codes:

- `0`: signed out locally.
- `2`: no context selected.

**See also**: [`forge contexts remove`](/docs/reference/cli/contexts/#forge-contexts-remove),
[`forge auth status`](#forge-auth-status).

### forge auth status

Shows whether a login is stored for the context's server, or whether
`FORGE_TOKEN` is set when you target a server without a context. It does not
contact the server, so it does not tell you whether the session is still
valid; use [`forge auth whoami`](#forge-auth-whoami) for that.

**Synopsis**

```text
forge auth status [OPTIONS]
```

**Arguments and flags**

This command takes no arguments.

**Examples**

```sh
# Check the current context
forge auth status

# Sign in only when no login is stored
forge auth status >/dev/null 2>&1 || forge auth login
```

**Output**

```text
{
  "context": "lab",
  "instance_id": "01900000-0000-7000-8000-000000000001",
  "server": "https://forge.example.com",
  "signed_in": true
}
```

```json
{
  "result": {
    "context": "lab",
    "instance_id": "01900000-0000-7000-8000-000000000001",
    "server": "https://forge.example.com",
    "signed_in": true
  },
  "schema": "forge.cli/v1"
}
```

Exit codes:

- `0`: a login is stored.
- `3`: not signed in (`not_signed_in`). The CLI prints only the error.

**See also**: [`forge auth whoami`](#forge-auth-whoami),
[`forge contexts list`](/docs/reference/cli/contexts/#forge-contexts-list).

### forge auth whoami

Asks the server who you are: the user, the role bindings and whether the
session is MFA-verified. Any signed-in user can run it.

**Synopsis**

```text
forge auth whoami [OPTIONS]
```

**Arguments and flags**

This command takes no arguments.

**Examples**

```sh
# Show the signed-in user
forge auth whoami

# Check in a script whether the session is MFA-verified
forge -o json auth whoami | jq .result.mfa
```

**Output**

```text
user      admin
name      Administrator
email     -
mfa       verified
role      platform_admin on platform:root
```

```json
{
  "result": {
    "bindings": [
      {
        "created_at": 1794554225245,
        "id": "01900000-0000-7000-8000-000000000002",
        "role": "platform_admin",
        "scope": {
          "id": "root",
          "kind": "platform"
        },
        "user_id": "01900000-0000-7000-8000-000000000003"
      }
    ],
    "mfa": true,
    "mfa_enrolled": false,
    "session_kind": "bearer",
    "user": {
      "created_at": 1794554225243,
      "disabled": false,
      "display_name": "Administrator",
      "email": null,
      "id": "01900000-0000-7000-8000-000000000003",
      "oidc_subject": null,
      "username": "admin"
    }
  },
  "schema": "forge.cli/v1"
}
```

The table shows each role binding's scope as `kind:id`. `mfa` is whether this session is MFA-verified; `mfa_enrolled` is
whether the account has an authenticator app.

Exit codes:

- `0`: success.
- `3`: not signed in, or the session ended.
- `9`: the server is unreachable.

**See also**: [`forge auth status`](#forge-auth-status),
[Roles and access](/docs/guides/roles-and-access/).

### forge auth sessions list

Lists your own sessions on the server: each browser, app and CLI signed in as
you, newest first. Uses `GET /api/v1/me/sessions`. Any signed-in user can
list their own; nobody sees another user's sessions here. Terminal and exec
sessions on nodes are a different thing: see
[`forge sessions`](/docs/reference/cli/sessions/).

**Synopsis**

```text
forge auth sessions list [OPTIONS]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--limit <N>` | integer | `50` | no | Rows per page. `0` prints every row | `--limit 100` |
| `--page <N>` | integer, from 1 | `1` | no | Page to print. The footer under the table says which page comes next | `--page 2` |
| `--all` | flag | off | no | Every row on one page (same as `--limit 0`). Cannot be combined with `--page` | `--all` |

**Examples**

```sh
# Your sessions
forge auth sessions list

# Ids of every session but the one this CLI uses
forge -o json auth sessions list | jq -r '.result[] | select(.current | not) | .id'
```

**Output**

```text
$ forge auth sessions list
ID                                    KIND     CURRENT  IP          LAST SEEN            CREATED              EXPIRES              USER AGENT
01900000-0000-7000-8000-0000000000c1  cli      true     192.0.2.10  2026-12-13 10:04:19  2026-12-13 08:30:02  2026-12-14 08:30:02  forge-cli/0.9.0
01900000-0000-7000-8000-0000000000c2  browser  false    192.0.2.24  2026-12-12 17:40:55  2026-12-12 09:12:44  2026-12-13 21:12:44  Mozilla/5.0 (X11; Linux x86_64) Firefox/133.0
```

```json
$ forge -o json auth sessions list
{
  "result": [
    {
      "created_at": 1797150602000,
      "current": true,
      "expires_at": 1797237002000,
      "id": "01900000-0000-7000-8000-0000000000c1",
      "ip": "192.0.2.10",
      "kind": "cli",
      "last_seen": 1797156259000,
      "user_agent": "forge-cli/0.9.0"
    }
  ],
  "schema": "forge.cli/v1"
}
```

`current` is `true` for the session this CLI is using. Times are in epoch
milliseconds. `ip` and `user_agent` are what the server saw when the session
was last used, and can be `null`. The ids are not tokens: knowing one does not
let anyone use the session. Shape from the API types; not captured on a live
system.

Exit codes: `0` success; `3` not signed in; `9` server unreachable.

**See also**: [`forge auth sessions revoke`](#forge-auth-sessions-revoke),
[`forge auth logout`](#forge-auth-logout).

### forge auth sessions revoke

Signs one of your sessions out, for example a browser on a machine you no
longer use. Uses `DELETE /api/v1/me/sessions/{id}`. You can give the full id
or a prefix that matches one session only. Before it runs, it asks you to
type the id or prefix exactly as you gave it; `--yes` cannot skip this (see
[typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation)). When the
session is the one this CLI uses, the question says so, and you are signed
out. Audited as `session.revoke`.

**Synopsis**

```text
forge auth sessions revoke [OPTIONS] <ID>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | session id, or a unique prefix of one | — | yes | The session to sign out, from [`forge auth sessions list`](#forge-auth-sessions-list) | `01900000-0000-7000-8000-0000000000c2` |

**Examples**

```sh
# Sign out a browser session; type the id when asked
forge auth sessions revoke 01900000-0000-7000-8000-0000000000c2
```

**Output**

```text
$ forge auth sessions revoke 01900000-0000-7000-8000-0000000000c2
Sign out the session 01900000-0000-7000-8000-0000000000c2?
Type `01900000-0000-7000-8000-0000000000c2` to confirm: 01900000-0000-7000-8000-0000000000c2
revoked  01900000-0000-7000-8000-0000000000c2
```

```json
$ forge -o json auth sessions revoke 01900000-0000-7000-8000-0000000000c2
{
  "result": { "revoked": "01900000-0000-7000-8000-0000000000c2" },
  "schema": "forge.cli/v1"
}
```

Shape from the CLI source; not captured on a live system.

Exit codes: `0` signed out; `1` the text you typed did not match
(`cancelled`); `2` the prefix matches more than one session (`ambiguous`),
or no terminal to confirm on (`confirmation_needs_terminal`); `3` not signed in; `6` no session of yours has that id; `9` server
unreachable.

**See also**: [`forge auth sessions list`](#forge-auth-sessions-list),
[`forge auth logout`](#forge-auth-logout).
