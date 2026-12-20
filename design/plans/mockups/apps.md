# Applications

**Mockup:** [apps.html](apps.html) · **Route:** `/apps` · **Sidebar:** Applications

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.apps` in `assets/pages.js`.

## Purpose

An aaPanel-style launcher: built-in tools, web UIs of services (proxied through Forge with the user's session) and plugins, each opening its own page.

## Layout

- Page header with Add app.
- Four sections: Built-in tools, Service UIs, Databases, Plugins; each a grid of tiles (icon in a coloured rounded square, name, sub-line).
- An **SSO** marker on tiles that open signed in through the gateway (see [access.md](access.md)).
- Databases has a Manage link to App access › Databases.
- Plugins section ends with an Add plugin tile.

## Data

- Built-ins are static: File manager, Terminal, DB Studio, Scheduled tasks, Backups, Firewall. DB Studio opens CloudBeaver signed in, in a new tab.
- Databases: every database service with a managed connection (engine colour, environment).
- Service UIs: services with an HTTP port that the user can view, plus a chosen name/icon/colour.
- Plugins: installed signed plugins and their enabled state.

## Interactions

- Tile click → app.html?id=… (service UIs and plugins). DB Studio opens `launch.html` in a new tab.
- Database tile click → the Open menu: each client it opens in, with the tier the user gets, and "Open as superuser" (asks for MFA).
- Add app drawer: kind (service UI / plugin / bookmark), service picker, name, icon colour, who can open it.
- A red dot on a tile means the backing service is not running; disabled plugins are dimmed.

## States

- No service UIs: section shows one dashed 'Add a service UI' tile.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Opening a service UI never exposes the service port publicly; it goes through the gateway origin (never the console origin) and a one-time ticket.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
