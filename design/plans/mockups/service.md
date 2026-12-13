# Service

**Mockup:** [service.html](service.html) · **Route:** `/services/:id` · **Sidebar:** Projects

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.service` in `assets/pages.js`.

## Purpose

One service: health, placement and scaling, deploys, logs, metrics, config.

## Layout

- Header: tile, name, status, kind, image, domain; actions **Open ▾** (primary, only when the service has a web UI or a database connection), Stop/Start, Restart, Terminal | Logs (button group: open the bottom dock), Deploy (drawer).
- Banners: failed deploy (with cause + roll back), replicas missing (with cause + fix).
- Tabs: Overview (CPU/Memory/Replicas KPIs with mini charts, replicas per node, CPU chart, details incl. 'managed with') · Placement & scaling · Deployments · Logs (Seq view, fixed to this service) · Metrics · Variables · Network (domains + internal DNS) · Storage · YAML (Monaco) · Web UI & access (only when relevant) · Settings.
- Settings: Source (per kind: image / compose / ExecStart + run-as user / exe + log-on account), Logging (ingest console output: inherit instance default / on / off; minimum level; ingest key; multiline), Health check, Deploy triggers, Danger zone.

## Data

- Service, placement policy, replicas with node + state, deploys, metrics, variables, routes, volumes, logs.

## Interactions

- Placement & scaling: stepper for replicas; target node group or specific nodes; spread; max per node; constraints; resources; update policy (parallel, delay, order, on failure); failover; autoscale. Live preview shows where each replica lands and warns when some cannot be placed.
- Open ▾ menu: the service's web UIs, then its database clients (pgAdmin, DB Studio…). Each row shows the tier the user would get and opens a new tab already signed in (see [access.md](access.md) and [launch.md](launch.md)). The footer explains the tier and offers "Open as superuser" (asks for MFA).
- Web UI & access tab: a Web UIs card (sign-in method, gateway address, Open, configure), a Database card (client buttons, a tiers table with who gets each, rotation age, the vault item), and Open sessions for this service with End.
- Console is not a tab: Terminal and Logs open the bottom dock (see _components.md › Bottom dock).

## States

- One-shot service (migrations): no replicas card; shows last run instead.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Native clusters get the same placement controls as Swarm; the scheduler label says which one places replicas.
- [ ] Docked console survives tab switches on the page.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
