# Sign in

**Mockup:** [login.html](login.html) · **Route:** `/login` · **Sidebar:** —

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.login` in `assets/pages.js`.

## Purpose

Password sign-in, then the MFA step when the install requires it.

## Layout

- Centered card with brand (from Settings › Branding: name, logo, login message).
- Step 1: username, password, Continue. Step 2: authenticator code, Sign in.
- Footer: Forgot password? and version.

## Data

- Existing auth endpoints (session login, MFA verify, password recovery).
- Branding: name, logo, login message, accent colours.

## Interactions

- Enter submits.
- After 3 failed attempts the self-hosted proof-of-work CAPTCHA is required (existing behaviour).

## States

- Wrong credentials: inline error under the password field, no hint which part was wrong.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Branding changes appear here without a rebuild.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
