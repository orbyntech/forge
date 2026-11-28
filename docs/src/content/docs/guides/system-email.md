---
title: Set up system email
description: Set the SMTP server Forge sends account mail through, such as password reset links, from the console or the command line, and send a test message.
sidebar:
  order: 3.2
---

This guide sets the SMTP server Forge uses for mail to people about their own
account: password reset links and "your password was changed" notices. Until
you set one, the sign-in page does not offer password reset by email. Alerts
are separate: they use their own [email channels](/docs/guides/email-alerts/).

Forge only sends mail, so it needs an SMTP server (your mail server, or a
provider's SMTP relay). It never reads a mailbox, so there is no IMAP setting.

## Before you begin

- **Console or `forge` CLI:** you hold the **Platform admin** role, with an
  MFA-verified session (or MFA turned off for the server). Nobody else can
  see or change these settings, even with `system.update` from a custom
  access profile.
- **Server host:** `forge-server system-email` needs a shell as the user that
  owns the data directory (`forge` on Linux) or an elevated PowerShell
  (Windows). Use it when nobody can sign in.
- The SMTP server's host name, port, encryption, a user name and password if
  it needs them, and the sender address it accepts.
- Reset links point at the server's public address, never at the address a
  request came in on (that one the client controls). Pin one under
  **Settings → Public address**, set `public_url` in `forge.toml`, or sign in
  once as an administrator on the address people use. See
  [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/).
- People who reset their own password need an email address on their
  account (**Profile**).

## Set the SMTP server

In the console:

1. Open **Administration → Settings** and find **System email**.
2. Fill in **SMTP server**, **Port** (empty uses 587 for STARTTLS, 465 for
   TLS, 25 for none) and **Encryption**.
3. If the server needs a login, fill in **User name** and **Password**. The
   password is sealed with the server's key and never shown again. To keep
   it when you change other fields, leave **Password** empty; it is kept only
   for the same server, port, encryption and user.
4. Fill in **From**, for example `Forge <forge@example.com>`, and optionally
   a **Subject prefix**.
5. Click **Save**. The badge shows **ready**.

With the `forge` CLI (the password comes from stdin, never a flag):

```sh
printf '%s' "$SMTP_PASSWORD" | forge settings system-email set \
  --host smtp.example.com --tls starttls --username forge \
  --password-stdin --from 'Forge <forge@example.com>' --yes
```

On the server host, Linux:

```sh
printf '%s\n' "$SMTP_PASSWORD" | sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml \
  system-email set --host smtp.example.com --username forge --password-stdin --from 'Forge <forge@example.com>'
```

On the server host, Windows (PowerShell as Administrator):

```powershell
$env:SMTP_PASSWORD | & "C:\Program Files\Orbyn Forge\forge-server.exe" --config "C:\ProgramData\Orbyn Forge\forge.toml" system-email set --host smtp.example.com --username forge --password-stdin --from "Forge <forge@example.com>"
```

A running server uses the new settings at once. Forge records
`server.system_email.update` in the audit log (never the password).

The same checks as an email channel apply: `--tls none` only where
`[alerts]` allows unencrypted targets, never with a user name, and an SMTP
host on an internal address only where `[alerts]` allows private targets.
See [Use an unencrypted relay](/docs/guides/email-alerts/#use-an-unencrypted-relay).

## Send a test

1. Under **System email**, click **Send test email to me**.
2. Check your mailbox for **[TEST] System email from Orbyn Forge**.

From the command line:

```sh
forge settings system-email test --to <address>
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml system-email test --to <address>
```

The answer says whether the SMTP server took the message, and its reply code
or the failure class. Forge records `server.system_email.test`.

## Verify

- `forge settings system-email get` shows `ready` and the server.
- Signed out, the sign-in page's **Forgot password?** asks for a username or
  email. `GET /api/capabilities` lists `auth.password_reset` as enabled.

## Stop account mail

Click **Stop account mail** under **System email**, or run
`forge settings system-email clear` (or `forge-server system-email clear` on
the host). Forge forgets the settings, sends no account mail, and the sign-in
page tells people to ask an administrator.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| Saving answers `smtp_host: … not allowed` or `tls: none sends mail unencrypted` | The host is on an internal address, or encryption is off, and `[alerts]` does not allow that | Use a public SMTP host with STARTTLS or TLS, or see [Use an unencrypted relay](/docs/guides/email-alerts/#use-an-unencrypted-relay) |
| Saving answers `password: required …` | A new user name, or the host, port or encryption changed | Type the password again |
| The test answers `smtp_reply` with a 5xx code | The SMTP server refused the login, the sender or the recipient | Check the user name, password and **From** address |
| The test answers `tls` | The server does not offer STARTTLS, or its certificate does not match the host name | Use the host name on the certificate, or **TLS (implicit)** on port 465 |
| The test answers `connect` or `timeout` | The server cannot reach the SMTP host or port | Check the host, port and outbound firewall |
| The badge says **ready** but **Forgot password?** says the server does not send reset emails | The server knows no public address | Pin one under **Settings → Public address** |

## Next steps

- [Recover account access](/docs/guides/recover-access/): what people see
  when they reset a password, and the server-side reset for administrators.
- [forge-server system-email](/docs/reference/cli/forge-server/#forge-server-system-email)
- [REST API](/docs/reference/rest-api/#system-email): the endpoints.
