---
title: Set up system email
description: Choose the email channel Forge sends account mail through, such as password reset links, and send a test message.
sidebar:
  order: 3.2
---

This guide picks the email channel Forge uses for mail to people about their
own account: password reset links and "your password was changed" notices.
Until you set one, the sign-in page does not offer password reset by email.

Email settings in Forge live on notification channels of kind `email` (SMTP
server, port, TLS mode, sender, and a sealed password). The system email is a
pointer to one of them, so you set up SMTP once and use it for alerts and
account mail alike. Forge uses the channel's SMTP server, **From** address and
subject prefix. It does not use the channel's recipients: account mail goes
to the person's own address.

## Before you begin

- You are a platform administrator (`system.update` on the platform) with an
  MFA-verified session, or MFA is turned off for the server.
- An email channel exists. To create one, follow
  [Send alerts by email](/docs/guides/email-alerts/#create-the-channel). A
  channel you only use for account mail can have yourself as its recipient.
- Reset links point at the server's public address, never at the address a
  request came in on (that one the client controls). Pin one under
  **Settings → Public address**, set `public_url` in `forge.toml`, or sign in
  once as an administrator on the address people use. See
  [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/).
- People who should reset their own password need an email address on their
  account (**Profile**).

## Choose the channel

1. Open **Administration → Settings** and find **System email**.
2. In **Email channel**, pick the channel. Channels that are turned off are
   marked **(off)**.
3. Click **Save**. The badge shows **ready**.

From the command line (the id is in `forge alerts channels list`):

```sh
forge settings system-email set <channel-id>
```

Forge records `server.system_email.update` in the audit log.

## Send a test

1. Under **System email**, click **Send test email to me**.
2. Check your mailbox for **[TEST] System email from Orbyn Forge**.

From the command line, to your own address or another one:

```sh
forge settings system-email test
forge settings system-email test --to <address>
```

The answer says whether the SMTP server took the message, and its reply code
or the failure class. Forge records `server.system_email.test`.

## Verify

- `forge settings system-email get` shows `ready` and the channel.
- Signed out, the sign-in page's **Forgot password?** opens a form that asks
  for a username or email. `GET /api/capabilities` lists
  `auth.password_reset` as enabled.

## Stop account mail

Click **Stop account mail** under **System email**, or run
`forge settings system-email clear`. Forge sends no account mail and the
sign-in page tells people to ask an administrator. Turning the channel off or
deleting it has the same effect, and the badge shows **channel off** or
**channel missing**.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| The test answers `blocked_target` | The SMTP host resolves to an internal address, or the channel uses `tls: none`, and `[alerts]` does not allow that | See [Use an unencrypted relay](/docs/guides/email-alerts/#use-an-unencrypted-relay) |
| The test answers `smtp_reply` with a 5xx code | The SMTP server refused the sender or the recipient | Check the channel's **From** address and that the server relays to that domain |
| The test answers `secret` | The channel has a user name but its password cannot be opened | Edit the channel and type the SMTP password again |
| The badge says **ready** but **Forgot password?** says the server does not send reset emails | The server knows no public address | Pin one under **Settings → Public address** |
| `409 not_configured` when you test | No channel is chosen, or it is off or deleted | Choose an email channel that is turned on |

## Next steps

- [Recover account access](/docs/guides/recover-access/): what people see
  when they reset a password, and the server-side reset for administrators.
- [Send alerts by email](/docs/guides/email-alerts/): the channel's SMTP
  settings.
- [REST API](/docs/reference/rest-api/#system-email): the endpoints.
