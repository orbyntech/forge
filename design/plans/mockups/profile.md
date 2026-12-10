# Profile

**Mockup:** [profile.html](profile.html) · **Route:** `/profile` · **Sidebar:** account menu

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.profile` in `assets/pages.js`.

## Purpose

The signed-in user's own settings, reached from the account menu in the top-right of the header.

## Layout

- Header: avatar, name, email and role; Sign out.
- Tabs: Profile (name, email, username, time zone) · Security & MFA (password, authenticator, recovery codes, sessions) · API tokens · Preferences (theme, density, email me about…).

## Data

- Current user, sessions, personal tokens.

## Interactions

- Account menu (header): Profile, Security & MFA, API tokens, Preferences, theme toggle, Team & access, Documentation, Sign out.

## States

- MFA required but not enrolled: banner on every page until enrolled.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Sign out is available both in the account menu and on this page.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
