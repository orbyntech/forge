---
title: Credential vault
description: Keep accounts for nodes, services and clusters in the vault, reveal a password with an MFA check, rotate it and delete it, in the console or with the forge CLI.
sidebar:
  order: 9
---

This guide shows you how to store an account in the credential vault,
reveal its password, rotate it and delete it, in the console and with
[`forge vault`](/docs/reference/cli/vault/). The vault keeps the passwords
people need now and then, such as a database root login, encrypted in
Forge instead of in a spreadsheet or chat.

In the console the vault lives under **Admin → Secrets & registries** (the
old `/vault` link opens it), in tabs:

- **Vault**: accounts you keep for people.
- **Node logins**: logins Forge uses for onboarding and repairs. These are
  never shown; you can only delete them.
- **Registries**: image registry logins; see
  [Container registries](/docs/guides/registries/).

## Before you begin

- Only the **Platform admin** role can use the vault. Everyone else,
  including **Admin**, gets **Platform administrators only** in the console
  (exit code `4` in the CLI), and the attempt is recorded in the audit log.
  The vault holds the most sensitive logins, so it stays with the smallest
  group of people.
- Adding, changing and deleting credentials is the `secret.manage` action
  on the platform. It needs an MFA-verified session (when the server
  requires MFA), so a leaked API key or a session without MFA cannot
  overwrite or delete stored passwords.
- Revealing a password is the `secret.read` action. It needs an
  MFA-verified session and is refused for any API key, elevated or not. A
  CLI signed in with `forge auth login` is a person's session, not an API
  key, so it can reveal after a step-up.
- Attaching a credential to a service as a secret or config file, or to a
  Swarm secret, also needs `secret.read`. It works from a browser session or
  an elevated API key, because the value goes only to the node.
- Listing shows names and metadata only and needs no MFA.

## Add a credential

### In the console

1. Open **Admin → Secrets & registries**, stay on the **Vault** tab and
   select **Credential** in the table bar. The **New credential** drawer
   opens on the right.
2. Fill in the fields:

   | Field | Notes |
   | --- | --- |
   | **Name** | 1 to 100 characters, for example *Postgres root on lab-b* |
   | **Username** | Copied with one click from the list |
   | **Password** | Encrypted. **Generate** makes a strong 24-character one and shows it, so you can copy it to the system it belongs to |
   | **URL** | Optional: `https://`, `http://`, `ssh://` or `rdp://` |
   | **Tags** | For filtering, for example `prod` or `database`. Press <kbd>Enter</kbd> or a comma to add. Letters, digits and `- _ . :`, up to 40 characters, at most 20 tags. Stored in lower case |
   | **Linked to** | The nodes, services and clusters the account belongs to, at most 20 |
   | **Notes** | **Not** encrypted: never put secrets here |

3. Select **Save credential**.

Only the password is encrypted. Everything else is searchable metadata, so
you can find an account without revealing anything.

![The Vault tab's New credential drawer with the Generate button next to the password field](../../../assets/screenshots/credential-vault-new-credential.webp)

### With the CLI

The CLI never takes a password from a flag. Pipe it on stdin with
`--password-stdin`, so it stays out of shell history and the process list:

```sh
read -rs PW && printf '%s\n' "$PW" | forge vault add "Postgres root on lab-b" \
  --username postgres --url ssh://lab-b.example.com --password-stdin; unset PW
```

The command prints the new item, including its `id`. One trailing newline
is dropped. Add tags and links in the console: the CLI sets name,
username, URL, notes and password only.

## Find a credential

In the console, filter by **Linked to** or **Tag**, or search across names,
users, URLs, tags and links. A node's **Credentials** tab lists the
credentials linked to it. The **Used by** column shows the links, and
**Changed** shows when the item was last updated.

With the CLI:

```sh
forge vault list
```

```text
ID         NAME                    USERNAME  URL                        UPDATED
<item-id>  Postgres root on lab-b  postgres  ssh://lab-b.example.com    <date>
```

Passwords never appear in the list.

## Reveal a password

### In the console

1. Select the eye next to the dots in the **Password** column, or open the
   row menu and select **Reveal password**.
2. If your session is not MFA-verified, confirm in **Verify it's you**.

The password is shown for 30 seconds with a countdown, then hidden and
removed from the page. **Copy password** in the row menu copies it without
showing it; it is still a reveal and is audited. Clear your clipboard when
you are done.

### With the CLI

```sh
forge auth step-up
forge vault reveal "Postgres root on lab-b"
```

`<item>` is the id or the name, matched without regard to case. In table
output the command prints only the password, so you can pipe it. A device
or script sign-in never holds MFA, so step up first with your
authenticator code; see [`forge auth step-up`](/docs/reference/cli/auth/#forge-auth-step-up).
The command's output is never kept in [`forge history`](/docs/guides/cli-history/).

Every reveal is recorded in the audit log as `vault.reveal`, with the item,
never the password.

## Rotate a password

Change the password on the target system first, then store the new one, so
the vault never holds a password that does not work.

### In the console

1. Open the row menu and select **Edit**.
2. Enter the **New password**. Leave it empty to keep the current one.
3. Select **Save and rotate**. With the password field empty the button
   reads **Save** and only the other fields change.

### With the CLI

```sh
read -rs PW && printf '%s\n' "$PW" | forge vault update "Postgres root on lab-b" --password-stdin; unset PW
```

Without `--password-stdin` the update changes only the fields you pass
(`--name`, `--username`, `--url`, `--notes`). Tags and links stay as they
are. The change is audited as `vault.update` with `rotated: true`.

If services use the credential as a secret or config file, the audit
details name them under `services_to_redeploy`; redeploy them so they pick
up the new value.

## Delete a credential

In the console, open the row menu, select **Delete** and confirm. With the
CLI you retype the name or id you gave; `--yes` cannot skip it:

```sh
forge vault delete "Postgres root on lab-b"
```

```text
Delete vault item Postgres root on lab-b?
Type `Postgres root on lab-b` to confirm:
```

## Verify

- The credential appears in the list with its tags and links, and
  `forge vault list` shows it.
- After a reveal, **Observe → Audit log** shows `vault.reveal`. Adding,
  changing and deleting show `vault.create`, `vault.update` and
  `vault.delete`.

## Common mistakes

- **Putting a secret in Notes.** Notes are not encrypted and are searchable.
- **Revealing with an API key or in CI.** Reveal is refused for every API
  key. Automation should attach the credential to a service instead, so
  the value goes only to the node.
- **Rotating in the vault before the target system.** People then copy a
  password that does not work yet.
- **Running `forge vault delete` in a script.** Deletes need a person at a
  terminal to type the name; they fail with `confirmation_needs_terminal`.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Platform administrators only**, or exit code `4` with "the credential vault is for platform administrators" | You are not a platform administrator | Ask a platform administrator |
| "passwords cannot be revealed with an API key" | The request used an API key (`FORGE_TOKEN`), even an elevated one | Sign in with `forge auth login`, or reveal in the console |
| `step_up_required`, exit code `5` | The session is not MFA-verified | Run `forge auth step-up`, or confirm **Verify it's you** in the console |
| `400` "url: http(s)://, ssh:// or rdp://" | The URL has another scheme | Use one of those schemes, or leave the URL empty |
| `400` "tag …: letters, digits and - _ . : (up to 40)" | A tag has a space or another character | Use `-` instead of spaces |
| A name matches more than one item (exit code `2`) | Two items share the name | Use the id from `forge vault list` |
| The password disappears | Revealed passwords hide after 30 seconds | Reveal it again, or use **Copy password** |

## Next steps

- [`forge vault`](/docs/reference/cli/vault/): every command and flag.
- API: `GET`/`POST /vault/items`, `PUT`/`DELETE /vault/items/{id}` and
  `POST /vault/items/{id}/reveal` in the [REST API](/docs/reference/rest-api/).
- [Multi-factor authentication](/docs/guides/mfa/)
- [Add nodes](/docs/guides/add-nodes/): onboarding credentials appear under
  **Node logins** when you keep them.
