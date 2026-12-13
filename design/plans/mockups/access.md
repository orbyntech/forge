# App access

**Mockup:** [access.html](access.html) · **Route:** `/app-access` · **Sidebar:** Admin › App access

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.access` in `assets/pages.js`. The design and its reasoning are in [app-sso-gateway.md](../app-sso-gateway.md).

## Purpose

One place to manage single sign-on into app web UIs (Grafana, pgAdmin, phpMyAdmin, ClickHouse Play…) and database clients. Everything opens in a new tab on the gateway origin (`apps.forge.example.com`), already signed in. Admin passwords stay in the vault.

## Layout

- Page header with Gateway (jumps to the Gateway tab) and Web UI (add drawer). The info tip explains the gateway in two sentences.
- KPI row:
  - Web UIs, with how many have single sign-on;
  - Databases, with engines and how many need rotation;
  - Companion tools running;
  - Open sessions.
- A flow strip shows the path one click takes: You click Open, then a one-time ticket, then the gateway origin, then the gateway signs you in, then the app on 127.0.0.1 or on a node through a tunnel.
- Tabs:
  - **Web UIs:** a table with app, service, sign-in method badge, gateway address and status, plus Open (new tab). The quick filter is single sign-on / not managed; facets are sign-in and project.
  - **Databases:** a table grouped by engine. Columns: database (name and environment), node:port, the clients it opens in, tier badges (Read-only, Read/write, Superuser), the admin password's vault item and its rotation age (amber past 60 days), and an Open ▾ button that opens the Open menu.
  - **Companion tools:** a card per tool (DB Studio, pgAdmin 4, phpMyAdmin, Redis Commander, Adminer).
    - Each card shows status, licence, sign-in method, gateway address, system user, listen address and memory, plus the engines it supports.
    - Actions are Open, Restart and settings, or Start when stopped and Install when not installed.
    - A tool that isn't installed has a dashed card.
  - **Sessions:** who has which app open, with access tier or app role, started, last active (an idle badge), source IP and time left. End per row, and End all.
  - **Gateway:** settings cards.
    - **Address:** path on a separate origin (recommended), path on a separate port, or a subdomain per app; also hostname and certificate.
    - **Sessions:** idle timeout, longest session, ending app sessions on Forge sign-out, MFA for the superuser tier, a reason on protected environments, and embedding in the console.
    - **Identity headers:** a read-only table.
    - **Audit:** record every open (always on), and SQL recording from DB Studio.

## Data

- Web UI: id, service, name, icon, colour, sign-in adapter, gateway path, role map (Forge role → app role), who can open it, idle timeout.
- Database connection: service, engine, clients, tiers, admin user, vault item per tier, rotation policy, last rotated.
- Companion tool: package, version, licence, status, system user, port, memory, adapter, gateway path, engines.
- Session: person, app, target, tier or role, started, last active, IP, expiry.

## Interactions

- Opening an app never shows a password. Open links go to `launch.html`; in the product the console POSTs a one-time ticket instead.
- Web UI drawer:
  - service (when adding), name and preset, the gateway address as a fixed prefix plus a path, and the sign-in method (all five with explanations);
  - role mapping rows: Forge role → app role, or No access;
  - who can open it, idle timeout, and Show in Applications;
  - for "App's own login", a note pointing at the vault item.
- Database drawer:
  - a facts grid: environment, node and address, how it's reached (cluster network or port tunnel), admin account;
  - Open with: a checkbox per client;
  - Access tiers: tier, database user and vault item, rotated, and a Rotate button (with confirmation);
  - Who gets which tier: Forge role → tier;
  - rotation interval, read-only statement timeout, and a protected-environment warning;
  - Test connection.
- Tool drawer: where it runs (beside the Forge server, or on a node), system user, listen address, memory limit, update policy, gateway path, and the connections it will get. Install or Save; Uninstall needs confirmation.
- End session and End all ask for confirmation.

## States

- Tool stopped: card greyed, with Start; its databases' Open menu marks it "stopped".
- Admin password older than 60 days: amber rotation age, counted in the KPI.
- No web UIs or databases yet: the tables show their empty states, with the add action.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- The flow strip scrolls sideways inside its card. Tool cards reflow into one column.
- Tables adapt to their own width and become cards on phones.
- Verified with `?selftest=1` at 390px and at 1440px: no JS errors, no sideways scroll.

## Acceptance

- [ ] App UIs are only ever served on the gateway origin, never on the console's origin.
- [ ] No password, ticket or token appears in a URL, a page or a log; rotation and reveals are audited.
- [ ] The tier and app role a user gets follow their Forge role on the environment, re-checked every 15 s.
- [ ] Superuser access asks for MFA every time, and for a reason on protected environments.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
