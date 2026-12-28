---
title: Multi-factor authentication
description: Enroll an authenticator app or a passkey and use step-up MFA for sensitive actions.
sidebar:
  order: 3
---

This guide shows you how to protect your account with an authenticator app
(TOTP) and how to verify yourself when an action needs MFA. Forge has two
second factors: an authenticator app and [passkeys](/docs/guides/passkeys/).
Either one gives you an MFA-verified session.

## Before you begin

- Any signed-in user can enroll. No role is needed.
- You need an authenticator app (any TOTP app) or a device that supports
  passkeys.
- MFA is your own choice. Once you enroll a factor, Forge asks for it every
  time you sign in. Once you have a passkey, signing in needs the passkey: a
  password with an authenticator code no longer opens your account.
- Whether sensitive actions also need MFA is the server operator's choice:
  `[security] require_mfa` in `forge.toml`, `false` by default. While it is
  off, no action asks for MFA and the step-up below does not happen. See
  [MFA is your choice](/docs/security/#mfa-is-your-choice).

## Enroll an authenticator app

1. Open **Profile → Password & security** in the account menu.
2. Under **Multi-factor authentication**, select **Set up authenticator app**.
3. Scan the QR code with your app, or type the key shown under it.
4. Enter the code from the app in **Code from the app**. If this is your
   first sign-in factor (no authenticator app and no passkey yet), also
   enter your **Current password**. Accounts that sign in through single
   sign-on have no password: set the app up within 5 minutes of signing in.
   Select **Verify and enable**.

   :::caution
   For an account without a password, a session cookie stolen within 5
   minutes of a single sign-on sign-in is enough to add the first factor.
   This is inherent to accounts that sign in only through SSO.
   :::
5. Sign out and sign in again with a code. The session you enrolled in is
   not MFA-verified until you do, or until you step up (below).

From then on, every password sign-in asks for a **One-time code**, or for a
passkey if you have one. Forge stores the secret envelope-encrypted.

To use a passkey instead, or as well, see [Passkeys](/docs/guides/passkeys/).

## Choose which methods people can set up

A platform administrator turns authenticator apps or passkeys off for new
set-ups under **Profile → Sign-in & MFA policy**, at **Methods people can set up**. One of the two
always stays on. Nobody loses a factor they have:

- **Authenticator apps off:** people whose only factor is an app keep using
  it until they add a passkey. Someone with a passkey verifies with the
  passkey only, also for sensitive actions. In a terminal that is
  `forge auth step-up --browser`. You can turn apps off only when you
  opened the console over HTTPS with a host name, because browsers offer
  passkeys nowhere else.
- **Passkeys off:** nobody can add one. Existing passkeys keep working and
  stay needed to sign in.

## Verify yourself for a sensitive action (step-up)

This applies only when the server requires MFA (`[security] require_mfa = true`).

If your session is not MFA-verified and you start a sensitive action, Forge
shows **Verify it's you**. Confirm with a passkey or a 6-digit code,
whichever you have. Forge upgrades the session and retries the action. You do
not need to sign out.

Revoking or removing a node always asks for a fresh authenticator code, even
in a verified session. Without an authenticator app you cannot revoke or
remove a node while MFA is required: Forge refuses with `step_up_required`
and asks you to set one up first. A session that verified a passkey is the
exception.

The `forge` CLI asks for the code itself when a command needs MFA, or you run
`forge auth step-up`. To use a passkey for the CLI, run
`forge auth step-up --browser`. See
[Sign in to the CLI on a server or over SSH](/docs/guides/cli-headless-login/).

## Which actions need MFA

The guardrail policy `guard:sensitive-requires-mfa` (`policies/guardrails.cedar`)
requires an MFA-verified session for these 32 Cedar actions:

| Area | Actions |
| --- | --- |
| Nodes | `server.command`, `process.manage`, `node.onboard`, `terminal.open`, `health.command` |
| Access to nodes | `remote.grant`, `remote.rules`, `remote.approve`, `remote.break_glass`, `remote.replay` |
| Network | `network.tunnel`, `network.tunnel.any`, `proxy.manage`, `certificate.use` |
| Software and platform | `package.manage`, `plugin.manage`, `system.update`, `analytics.configure` |
| Containers and stacks | `stack.privileged`, `swarm.manage`, `registry.manage`, `container.exec`, `container.inspect_env` |
| Files | `file.write`, `file.delete`, `file.admin` |
| Secrets and data | `secret.read`, `secret.manage`, `db.admin` |
| Access and integrations | `access.manage`, `webhook.manage`, `notification.manage` |

Some requests also need an MFA-verified session although their Cedar action
is not in that list. The API handler checks it itself:

- creating, disabling and deleting a user;
- granting a role;
- assigning an access profile, publishing a profile and adding a group
  member;
- creating a webhook that gets its own service account;
- purging a service's stored logs;
- turning off an environment's protection;
- creating an elevated API key or service-account token;
- writing server settings: the public address, allowed hosts, system email
  and the runtime MFA switch (**Profile → Sign-in & MFA policy**), and the
  analytics settings and restarts;
- running a query on the analytics store (**Settings → Analytics**).

An API key has no second factor behind it, so where MFA is required a
normal key cannot run these actions. A key or service-account token created
as **elevated** can, while `[security] allow_elevated_tokens` is on: create
it from an MFA-verified session (`forge api-keys create --elevated`). The
audit log shows such calls with `token_id` and `elevated: true`. Where the
server does not require MFA (the default), every key counts as MFA-verified like a browser
session (see
[MFA is your choice](/docs/security/#mfa-is-your-choice)). App tokens
obtained through OAuth inherit the MFA state of the browser session that
authorised them. See the [Cedar schema](/docs/reference/cedar-schema/) for which
roles hold each action.

## Review after you turn MFA on

Turning MFA on applies to every new action at once. Three things from before
need a look:

| What | What happens to it | What to do |
| --- | --- | --- |
| Approvals of privileged services that [webhooks and tag watches](/docs/guides/deploy-webhooks/) reuse | An approval given without a verified factor stops counting. The next automatic deploy is refused with `403` | Deploy the service once from an MFA-verified session. `GET /api/v1/services/<id>/privileged-approvals` shows `verified` for each approval, and `proof`: a person's factor or an elevated key |
| Elevated API keys and tokens | They keep running MFA-guarded actions without a second factor | List them (below) and revoke those that need not be elevated |
| Jobs already queued, and restarts and certificate renewals of what is already deployed | They keep the MFA state they were submitted with, so running services are not interrupted | Cancel queued jobs you do not want under **Jobs** |

To list the elevated keys, a platform admin runs, for each user and each service account:

```sh
# A user's elevated API keys
forge -o json api-keys list --user <user-id> --all | jq '.result[] | select(.elevated)'
# A service account's elevated tokens
forge -o json service-accounts tokens <account> | jq '.result[] | select(.elevated)'
```

`forge users list` and `forge service-accounts list` give the ids and names.
Revoke the keys that no longer need to be elevated. To make every elevated
key act as a normal key at once, set `[security] allow_elevated_tokens = false`.

## Verify

- **Profile → Password & security** shows **Authenticator app enrolled.** under
  **Multi-factor authentication**.
- After you sign in with a code, the **Your account** panel under **Profile → General** shows the
  **MFA verified** badge instead of **password only**.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| "This session was not MFA-verified" under **Multi-factor authentication** | You enrolled during this session | Sign out and sign in with a code, or step up when asked |
| "enter your current password to set up an authenticator" | This is your first factor, and Forge asks for the password so a stolen session can't add one | Enter your **Current password** |
| "verify it's you with your code or passkey (step up) first" | You already have an authenticator app or a passkey, and this session did not verify it. This applies even when MFA is turned off for the server | Step up with your current code or passkey, then set up the new app |
| "sign out and sign in again with single sign-on, then add it within 5 minutes" | Your account signs in through single sign-on and has no password to confirm | Sign out, sign in again with SSO, and set up the app within 5 minutes |
| "this server no longer accepts new authenticator apps" (or "new passkeys") | An administrator turned that method off | Set up the other method |
| "this server takes no codes from an account with a passkey" | Authenticator apps are turned off and you have a passkey | Verify with your passkey; in a terminal, run `forge auth step-up --browser` |
| Code is refused | The device clock is off, or the code was already used | Sync the phone's clock; wait for the next code. Each code works once |
| Step-up is refused even with a correct code | 10 failed attempts within 15 minutes lock step-up for the account | Wait for the window to pass |
| Lost the device with the authenticator app | No second factor left | Sign in with a passkey if you have one, or ask the server operator to run `forge-server reset-mfa <login>`. See [Passkeys](/docs/guides/passkeys/#recover-access) |
| "this account signs in with a passkey" | The account has a passkey, so a password with a code is not enough | Confirm with the passkey when the browser asks. Lost it? See [Recover access](/docs/guides/passkeys/#recover-access) |
| Forgot the password | A reset link by email still asks for your authenticator code or passkey | Use **Forgot password?** on the sign-in page, or ask the server operator to run `forge-server reset-password`. See [Recover account access](/docs/guides/recover-access/) |
| Sensitive actions fail with an API key | MFA is required on this server, and a normal key carries no second factor | Use an elevated key, or the console or the `forge` CLI signed in with a context |
| **Set up an authenticator app first** when you step up | Your account has no second factor yet | Open **Profile → Password & security** (`/profile/security`) and add an authenticator app or passkey |

## Next steps

- [Passkeys](/docs/guides/passkeys/)
- [Roles and access](/docs/guides/roles-and-access/)
- Sign-in endpoints (`/api/v1/auth/login`, `/auth/totp`, `/auth/step-up`):
  [REST API](/docs/reference/rest-api/)
