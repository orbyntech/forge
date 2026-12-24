---
title: Recover account access
description: Reset a forgotten password from the sign-in page by email, or on the server host when nobody can sign in.
sidebar:
  order: 3.1
---

This guide gets a person back into Forge after they forget their password.
There are two ways: a reset link by email, which people use on their own, and
`forge-server reset-password` on the server host, for an administrator who is
locked out or a server without email. For a lost authenticator app or
passkey, see [Passkeys](/docs/guides/passkeys/#recover-access).

## Before you begin

- **By email:** an administrator has [set up system email](/docs/guides/system-email/),
  and the account has an email address and a password. Accounts that sign in
  only through single sign-on reset their password at the identity provider.
- **On the server host:** shell access as the user that owns the data
  directory (`forge` on Linux) or an elevated PowerShell (Windows). Anyone with
  that access already controls Forge, so the command adds no new way in.

## Reset a password by email

1. On the sign-in page, click **Forgot password?**.
2. Type your username or email and click **Email me a reset link**. The page
   answers the same way whether or not the account exists.
3. Open the email **Reset your Orbyn Forge password** and click the link
   within 30 minutes. The link works once.
4. Type the new password twice (at least 12 characters). If your account has
   a passkey, Forge asks you to confirm with it; if it has an authenticator app
   only, also type a current code. The link alone is not enough to take over an
   account.
5. Click **Set new password**, then sign in with it.

Forge signs out every session of the account (browser, apps, CLI and AI
connectors) and emails a **Your Orbyn Forge password was changed** notice.
API keys keep working; revoke them under **Profile → API keys** if the
account may be compromised.

How the link is protected:

- It points at the server's public address, never at the address in the
  request, so nobody can make Forge mail a link to another site.
- The token is in the URL fragment (`#token=…`), which the browser does not
  send to the server, so it never appears in request logs. The page removes
  it from the address bar.
- Forge stores only a hash of the token. Using the link, changing the
  password any other way, or a reset on the server host voids it.
- Requests are limited to 3 per sign-in name and 10 per client address in
  15 minutes, and need the same proof-of-work challenge as sign-in. Wrong
  links and wrong codes count towards the sign-in lockout of the address.

## Reset a password on the server host

Use this when the only administrator is locked out, or the server sends no
email. Run it with the configuration file the service uses.

On Linux:

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml reset-password <username-or-email> --generate
```

On Windows, in PowerShell as Administrator:

```powershell
& "C:\Program Files\Orbyn Forge\forge-server.exe" --config "C:\ProgramData\Orbyn Forge\forge.toml" reset-password <username-or-email> --generate
```

`--generate` prints a new random password once. To choose the password
yourself, pipe it in with `--password-stdin` instead; it never goes on the
command line. Add `--revoke-api-keys` when the account may be compromised.
The command works whether the server is running or not. See
[forge-server reset-password](/docs/reference/cli/forge-server/#forge-server-reset-password).

Give the person the new password over a channel you trust, and ask them to
change it under **Profile → Password & security** after they sign in.

## Verify

- The person signs in with the new password.
- **Audit** shows `auth.password.reset` (`via: "email"` from a link, or
  `via: "forge-server reset-password"` with the actor `system:forge`).
  Requests show as `auth.password.reset_requested`, with `sent` and the SMTP
  result, or `denied` with the reason (for example, no account that can reset
  by email).

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Forgot password?** says the server does not send reset emails | System email is not set, or the server knows no public address | [Set up system email](/docs/guides/system-email/), or use the server-host reset |
| No email arrives | The account has no email address, is disabled or signs in only through SSO; or the SMTP server refused the message | Check the audit entry `auth.password.reset_requested`: its `reason` or `result` says which |
| "This link does not work" | The link was used, is older than 30 minutes, or a newer password change voided it | Ask for a new link |
| "That code is not valid" | The authenticator code is wrong or was already used | Wait for the next code. Lost the device? An administrator runs `forge-server reset-mfa` |
| The page asks for a passkey you no longer have | The account has a passkey, so a code is not accepted | An administrator removes the passkeys or runs `forge-server reset-mfa`. See [Passkeys](/docs/guides/passkeys/#recover-access) |
| `429 throttled` | Too many requests for the name or from the address | Wait 15 minutes |
| `reset-password` says `password must be at least 12 characters` | The password policy | Use a longer password, or `--generate` |

## Next steps

- [Set up system email](/docs/guides/system-email/)
- [Multi-factor authentication](/docs/guides/mfa/)
- [Passkeys](/docs/guides/passkeys/#recover-access)
- [REST API](/docs/reference/rest-api/#password-reset)
