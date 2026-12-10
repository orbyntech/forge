# Application

**Mockup:** [app.html](app.html) · **Route:** `/apps/:id` · **Sidebar:** Applications

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.app` in `assets/pages.js`.

## Purpose

The page an application tile opens.

## Layout

- Header: app icon, name, kind badge, backing service link + status; actions Open in new tab (service UIs), Pin, Settings.
- App dock: small icons for other apps to switch quickly.
- Body by kind: File manager (node picker, folder tree, file table); Terminal (node picker, audited); Databases (connections list, SQL editor in Monaco, result table); Scheduled tasks (table with Run now); Backups (volumes with Back up/Restore); Firewall (rules nested by node); service UI or plugin (embedded frame with an address bar showing the proxied URL).

## Data

- Per kind; service UIs use the proxy path /apps/:id/.
- File manager uses the existing node file API; terminal uses the agent terminal; database queries run with a read-only role and a timeout.

## Interactions

- Pin adds the tile to the Overview launcher.
- Every terminal and query is audited.

## States

- Backing service stopped: frame replaced by a card with Start service.
- Plugin disabled: card with Enable.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] The embedded frame keeps the user's session; no second login.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
