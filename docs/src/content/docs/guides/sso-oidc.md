---
title: Single sign-on (OIDC)
description: Let people sign in to Forge with Entra ID, Okta, Google, Keycloak or any OpenID Connect provider.
sidebar:
  order: 4
---

This guide connects Forge to an OpenID Connect (OIDC) provider such as
Entra ID, Okta, Google or Keycloak, so people sign in with **Sign in with
SSO** instead of a Forge password. Each step says why it is needed, because
a missing piece stops `forge-server` from starting.

## Before you begin

- Root on the Forge server (Administrator on Windows), to edit `forge.toml`
  and restart the service. SSO is configured in the file only; there is no
  console or API setting for it.
- An administrator account at your identity provider.
- A **pinned public address**: `public_url` in `forge.toml`, or the runtime
  public address (**Settings → Server**, `forge settings public-address set`
  or `forge-server public-address set`). Forge builds the redirect URL from
  it and refuses to start with `[oidc]` but no pinned address. See
  [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/) and
  [Public address](/docs/reference/configuration/#public-address).
- Outbound HTTPS from the server to the provider, and the system CA bundle
  (see [Platforms](/docs/reference/platforms/)).
- To grant roles afterwards: **Platform admin**, or **Admin** on the scope
  ([Roles and access](/docs/guides/roles-and-access/)).

## Steps

### 1. Check the pinned address

The provider only sends people back to a redirect URI it knows, and Forge
derives that URI from the pinned address. Check it first:

```sh
forge settings public-address get
```

```text
EFFECTIVE                  SOURCE   SETTING                    CONFIGURED
https://forge.example.com  setting  https://forge.example.com  -
```

`SOURCE` must be `setting` (the runtime setting) or `config` (`public_url`
in `forge.toml`), not `last_admin` or `none`. On the server host without signing in:

```sh
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml public-address get
```

Your redirect URI is the effective address plus
`/api/v1/auth/oidc/callback`, for example
`https://forge.example.com/api/v1/auth/oidc/callback`.

### 2. Register Forge at your provider

Create an application at the provider with these settings:

| Setting | Value | Why |
| --- | --- | --- |
| Application type | Web, confidential client (with a client secret) | Forge exchanges the code on the server with the secret |
| Redirect URI | `<pinned-address>/api/v1/auth/oidc/callback` | Must match exactly, including scheme and port |
| Scopes | `openid email profile` | Forge reads the subject, the email and whether it is verified, and the name |

Note the issuer URL, the client id and the client secret. The issuer URL
is the address whose `/.well-known/openid-configuration` the provider
publishes, for example `https://login.example.com/realms/acme` on Keycloak.

:::caution
The provider must return `email_verified: true`. Forge refuses an
unverified email, because matching accounts by an email anyone could type
would let a stranger take over an account.
:::

### 3. Add the provider to forge.toml

Edit `/etc/forge/forge.toml` (`C:\ProgramData\Orbyn Forge\forge.toml` on
Windows):

```toml
[oidc]
issuer_url = "https://login.example.com/realms/acme"
client_id = "orbyn-forge"
client_secret_env = "FORGE_OIDC_CLIENT_SECRET"
auto_provision = false
```

| Key | Meaning |
| --- | --- |
| `issuer_url` | The provider's issuer. Forge discovers its endpoints from it at start |
| `client_id` | The client id from step 2 |
| `client_secret_env` | The **name** of the environment variable that holds the secret, never the secret itself |
| `auto_provision` | `true` creates an account, with no roles, for a person who signs in and has no account yet. Default `false` |

### 4. Pass the client secret through the environment

Keeping the secret out of `forge.toml` keeps it out of backups and file
copies of the configuration.

On Linux with systemd, run `sudo systemctl edit forge-server` and add:

```ini
[Service]
Environment=FORGE_OIDC_CLIENT_SECRET=<client-secret>
```

On Windows, Forge runs as the scheduled task **Orbyn Forge** under SYSTEM,
so set a machine-wide variable in an elevated PowerShell:

```powershell
[Environment]::SetEnvironmentVariable("FORGE_OIDC_CLIENT_SECRET", "<client-secret>", "Machine")
```

### 5. Restart Forge and check it started

Forge discovers the provider once, at start-up, so restart after every
change to `[oidc]`, the secret or the public address.

```sh
sudo systemctl restart forge-server
sudo systemctl status forge-server
```

On Windows:

```powershell
Stop-ScheduledTask -TaskName "Orbyn Forge"; Start-ScheduledTask -TaskName "Orbyn Forge"
```

If the service does not stay up, read the log with
`sudo journalctl -u forge-server -n 50`. A missing secret, a missing pinned
address and a failed discovery all stop the start; see
[Troubleshooting](#troubleshooting).

### 6. Prepare the accounts

Forge matches each SSO sign-in to an account in this order:

1. The provider's subject (`<issuer>|<sub>`), if the account was linked by
   an earlier SSO sign-in.
2. Otherwise the provider's **verified** email, matched against account
   emails. The account is then linked to the subject, so a later email
   change at the provider does not break it.
3. Otherwise, only with `auto_provision = true`, a new account with that
   email and no roles.

Choose one approach:

- **Pre-create the accounts** (`auto_provision = false`, the safer default):
  create each person with the same email they have at the provider, and
  grant their roles, before they sign in. Nobody else gets in.

  ```sh
  read -rs PW && printf '%s\n' "$PW" | forge users create dana --email dana@example.com \
    --display-name "Dana" --password-stdin; unset PW
  forge access grant dana developer environment:<environment-id> --yes
  ```

  The password is required to create a local account; the person can
  ignore it and use SSO.
- **Provision on first sign-in** (`auto_provision = true`): anyone your
  provider lets through gets an account with no roles. They can sign in but
  see nothing until you grant a role. Limit who may use the application at
  the provider.

## Verify

- The sign-in page shows **Sign in with SSO** below the password form.
- Sign in with it in a private window. The provider's page opens, and after
  you sign in there you land on the Forge **Overview**.
- On **Admin → Team & access → Members**, the person's **Sign-in** column
  shows **SSO**.
- As an **Admin** or **Platform admin**, **Profile → Sign-in & MFA policy**
  (account menu, **Profile**) shows **Single sign-on (OIDC)** as
  **enabled** with your issuer URL.
- The capability is on:

  ```sh
  forge -o json capabilities | jq -c '.result.capabilities[] | select(.id == "auth.oidc")'
  ```

  ```json
  {"id":"auth.oidc","enabled":true,"version":1}
  ```

- **Observe → Audit log** has an `auth.login` entry with method `oidc`. Refused
  sign-ins are recorded as denied.

<!-- screenshot: Profile, Sign-in & MFA policy tab showing Single sign-on (OIDC) enabled with the issuer URL -->

:::caution
Forge does not assume the provider checked a second factor, so an SSO
session is not MFA-verified. When the server requires MFA, people who run
sensitive actions also enrol an authenticator app or a passkey in Forge and
step up when asked. See [Multi-factor authentication](/docs/guides/mfa/).
:::

The flow uses PKCE, a nonce, single-use server-side state and a cookie
that ties the callback to the browser that started it. The discovery client
does not follow redirects.

## Common mistakes

- **No pinned address.** Forge refuses to start rather than guess a
  redirect URL.
- **Putting the secret in `client_secret_env`.** The key holds the name of
  a variable, for example `FORGE_OIDC_CLIENT_SECRET`.
- **Registering the console address with a trailing path or another
  port.** The redirect URI must match character for character.
- **Changing the public address without a restart.** The redirect URL is
  read at start; register the new callback and restart.
- **Enabling `auto_provision` with a provider open to everyone**, such as a
  public Google account. Anyone could create an account. Restrict the
  application at the provider, or pre-create accounts.
- **Forgetting roles.** A new SSO account can sign in but sees nothing.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `forge-server` does not start; the log says `[oidc] needs a pinned console address` | Neither `public_url` nor a runtime public address is set | Run `forge-server public-address set <url>` on the host (as the `forge` user), or set `public_url`, then restart |
| `forge-server` does not start; the log says `OIDC client secret env var … is not set` | The variable named in `client_secret_env` is not in the service's environment | Add it as in step 4 and restart. `sudo -E` or your shell's variables do not reach the service |
| `forge-server` does not start after adding `[oidc]`, with a discovery error | The server cannot reach `issuer_url` over HTTPS, the URL is wrong, or the CA is not trusted | Check `curl <issuer_url>/.well-known/openid-configuration` from the server, and the CA bundle |
| No **Sign in with SSO** button | `[oidc]` is missing, or you are looking at another Forge server | Check `forge capabilities` shows `auth.oidc` enabled |
| The provider reports a redirect URI mismatch | The registered URI differs from `<pinned-address>/api/v1/auth/oidc/callback` | Register the exact URI, including scheme and port, and restart Forge after changing the address |
| `invalid_credentials` ("invalid email or password") after the provider's page | No linked account, no account with that verified email, and `auto_provision = false` | Create the account with the same email, or turn on `auto_provision` |
| `provider_error` ("identity provider error"), `502` | The provider returned no email or an unverified one; the server log says `provider did not return a verified email` | Map a verified email claim at the provider, and request the `email` scope |
| `this sign-in was started in another browser; start it again here` | The callback reached a browser without the sign-in cookie, for example a copied link | Start again with **Sign in with SSO** in the same browser |
| `unknown or expired login state` | The sign-in took longer than 10 minutes, or the server restarted in between | Start again |
| `account disabled` (`403`) | The matched Forge account is disabled | **Enable** it on **Team & access → Members** |
| The person signs in but sees nothing | The account has no roles | Grant a role on **Admin → Team & access** |

## Next steps

- [Configuration reference](/docs/reference/configuration/) for every key.
- [Roles and access](/docs/guides/roles-and-access/)
- [Multi-factor authentication](/docs/guides/mfa/)
- [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/)
