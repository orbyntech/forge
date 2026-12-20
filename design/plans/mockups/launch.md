# Launch (new-tab sign-in)

**Mockup:** [launch.html](launch.html) · **Route:** `https://apps.<host>/_forge/launch (gateway origin)` · **Sidebar:** none (standalone page)

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.launch` in `assets/pages.js`. The design and its reasoning are in [app-sso-gateway.md](../app-sso-gateway.md).

## Purpose

The page a new tab shows while the gateway signs the user in to an app, and the place errors land. It lives on the gateway origin, not in the console.

## Layout

- Brand line (Orbyn Forge and the gateway hostname) above one centred card.
- Card header: app icon, app name, and the target (environment / service · engine).
- Success:
  - Steps that tick in one after another:
    1. Checked your access.
    2. Confirmed MFA (superuser only).
    3. Unsealed the credential ("stays on the server").
    4. Signed you in, with the method, user and tier or role.
    5. Opening, with the gateway URL.
  - Then a framed preview of the app: an address bar with a lock, the URL and a "user · tier" chip, and a database client or dashboard placeholder.
  - Footer: "The password was never sent to this browser", and Back to Forge.
- Step-up (superuser): an explanation, a reason field, "Open as Read/write instead", and Use passkey. A note says superuser sessions end after 1 hour.
- Denied: the user's role and the reason, with Back to Forge.
- Expired or used link: links work once and expire after 30 s, with "Open from Forge".
- App down: the gateway couldn't reach it on 127.0.0.1, with App access and "Start and retry".
- The mockup shows a row of state links (`?state=ok|stepup|denied|expired|down`) under the card.

## Data

- Target: `ui:<id>`, `tool:<id>`, or `db:<connection>:<client>[:admin]`.
- Result of the ticket exchange: user, tier or app role, adapter, credential item (name only), and the gateway path.

## Interactions

- In the product the console POSTs the ticket here; the gateway exchanges it, sets the app-scoped cookie and redirects to `/<app>/` as soon as the last step is done. The preview frame exists only in the mockup.
- A reload, or a copied link, shows the expired state. It never opens the app.

## States

- ok, stepup, denied, expired, down (see Layout).

## Responsive

- A single column up to 620px wide. Below 520px the preview hides its tree.
- Respects reduced motion: steps appear without animation.

## Acceptance

- [ ] The ticket is single use, lives 30 s, and is never in a URL.
- [ ] The page never contains a password or token.
- [ ] Denied and expired states never reveal whether the target exists to someone without access.
