---
title: Sign in from a desktop or mobile app
description: Sign a native app in to Forge with the OAuth authorization code flow and PKCE, call the API with the token, and adapt to each control plane's capabilities.
sidebar:
  order: 5
---

This guide shows you how a native app signs a user in to a Forge control
plane with OAuth 2.1 (authorization code + PKCE) and calls the API with the
resulting token. The `forge` CLI uses the same flow for `forge auth login`,
so you can compare your app's behaviour with it.

:::note
Forge does not ship a desktop or mobile app. This guide is for developers
who build one against the [REST API](/docs/reference/rest-api/).
:::

## Before you begin

- The user has a Forge account. The app acts with exactly that user's
  roles; it gets no rights of its own.
- The app uses the built-in public client `forge-app`. It has no client
  secret, which is why PKCE is required. Its allowed redirect URIs are:

  | Redirect URI | For |
  | --- | --- |
  | `http://127.0.0.1:<any-port>/callback` | Desktop apps that listen on a loopback port. Any port is accepted; the host and path must match |
  | `orbynforge://auth/callback` | Apps that register the `orbynforge://` URL scheme, such as mobile apps |

- The app can open the system browser. Use the system browser, not an
  embedded web view, so passkeys, SSO and the user's existing session work
  and the app never sees the password.
- To try the flow by hand: `curl`, `openssl` and a browser.

## Steps

### 1. Discover what the control plane supports

Both endpoints are public and need no token:

```http
GET /api/version
GET /api/capabilities
→ {"capabilities": [{"id": "auth.oidc", "version": 1, "enabled": true}, ...]}
```

Turn features on per capability, not per version, so one app can manage
control planes of different releases. The CLI shows the same list:

```sh
forge -o json capabilities
```

### 2. Make a PKCE verifier and challenge

The verifier is a random string of 43 to 128 characters that only the app
knows. The challenge is `BASE64URL(SHA256(verifier))` without padding,
always 43 characters. Forge accepts only the `S256` method.

```sh
VERIFIER=$(openssl rand -base64 48 | tr '+/' '-_' | tr -d '=\n')
CHALLENGE=$(printf '%s' "$VERIFIER" | openssl dgst -sha256 -binary | openssl base64 | tr '+/' '-_' | tr -d '=\n')
STATE=$(openssl rand -hex 16)
```

Why: a code intercepted on its way back to the app is useless without the
verifier, which never leaves the app.

### 3. Open the system browser at the authorize URL

```text
<forge-url>/oauth/authorize?response_type=code&client_id=forge-app
  &redirect_uri=http://127.0.0.1:<port>/callback
  &code_challenge=<challenge>&code_challenge_method=S256&state=<random>
```

<!-- screenshot: Forge sign-in page opened by an app's authorize URL, before the redirect back to the app -->

(One line, URL-encoded.) If the browser has no Forge session, Forge sends
the user to the sign-in page first and comes back afterwards. The user
signs in with password, MFA, a passkey or SSO, as usual.

### 4. Receive the code and check the state

Forge redirects to the redirect URI with `code` and `state` in the query:

```text
http://127.0.0.1:<port>/callback?code=<code>&state=<random>
```

Check that `state` is the value you sent, and stop if it is not: a
mismatch means the redirect did not come from your request. The code is
valid for 60 seconds and works once.

### 5. Exchange the code for tokens

```sh
curl -sS -X POST "<forge-url>/oauth/token" \
  --data-urlencode grant_type=authorization_code \
  --data-urlencode code=<code> \
  --data-urlencode code_verifier="$VERIFIER" \
  --data-urlencode client_id=forge-app \
  --data-urlencode redirect_uri=http://127.0.0.1:<port>/callback
```

```json
{"access_token": "…", "token_type": "Bearer", "expires_in": 3600, "refresh_token": "…"}
```

`redirect_uri` must be the same string as in step 3, including the port.

### 6. Call the API

Send `Authorization: Bearer <access_token>`. Bearer requests need no CSRF
token.

```sh
curl -sS "<forge-url>/api/v1/me" -H "Authorization: Bearer $ACCESS_TOKEN"
```

### 7. Refresh before the access token expires

The access token lasts one hour (`expires_in: 3600`). Refresh it with the
same endpoint:

```sh
curl -sS -X POST "<forge-url>/oauth/token" \
  --data-urlencode grant_type=refresh_token \
  --data-urlencode refresh_token="$REFRESH_TOKEN" \
  --data-urlencode client_id=forge-app
```

Refresh tokens rotate: each one works once, and the answer carries the next
one. Store it before you use the new access token. A refresh token stops
working `[security] refresh_token_days` after the original sign-in (30 days
by default); the user then signs in again.

:::caution
Store tokens in the operating system's keychain, never in plain files or
logs. The app's tokens carry the MFA state of the browser session that
authorised them, so a token from an MFA-verified session can run guarded
actions.
:::

## Verify

- `GET /api/v1/me` with the access token returns the user, their role
  bindings and `"mfa"`: whether the token counts as MFA-verified.
- The person sees the app's session in `forge auth sessions list`
  (`GET /api/v1/me/sessions`).

## Common mistakes

- **Using an embedded web view.** Passkeys and SSO may not work there, and
  users cannot tell whether they type their password into Forge.
- **Using `localhost` in the redirect URI.** Only `127.0.0.1` matches the
  loopback rule.
- **Reusing a refresh token.** After a refresh only the new one works.
- **Waiting too long between redirect and exchange.** The code expires
  after 60 seconds.
- **Sending a `resource` parameter.** The first-party client may not
  request a resource; that is for AI connectors.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `400` "redirect_uri not registered" before sign-in | The redirect URI is not one the client allows | Use `http://127.0.0.1:<port>/callback` or `orbynforge://auth/callback` |
| `400` "PKCE S256 code_challenge required" | No challenge, a method other than `S256`, or a challenge that is not 43 characters | Send `code_challenge_method=S256` and an unpadded base64url SHA-256 |
| `400` "response_type must be `code`" | Another response type | Use `response_type=code` |
| `invalid_grant` on the token exchange | The code was used twice or expired, the verifier does not match, or `client_id` or `redirect_uri` differ from step 3 | Start again with a new verifier and code |
| `unsupported_grant_type` | A grant other than `authorization_code` or `refresh_token` (or the device grant) | Use one of these grants |
| `401` after about an hour | The access token expired | Refresh it |
| Refresh fails with `invalid_grant` | The refresh token was already used, or reached its absolute lifetime | Sign the user in again |
| An MFA-guarded call answers `403` `step_up_required` | The authorising browser session was not MFA-verified | Call `POST /api/v1/auth/step-up` with the user's code, or have the user step up in the browser and sign in again |

## Next steps

- [REST API](/docs/reference/rest-api/) for every endpoint, including
  [step-up for bearer sessions](/docs/reference/rest-api/#step-up-for-bearer-sessions).
- [Sign in to the CLI on a server or over SSH](/docs/guides/cli-headless-login/)
  for the device flow, for machines without a browser.
- [Connect AI agents](/docs/guides/connect-ai-agents/) for MCP clients that register
  their own OAuth client.
