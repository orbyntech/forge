# Ingress

**Mockup:** [ingress.html](ingress.html) · **Route:** `/ingress` · **Sidebar:** Ingress (Traffic)

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.ingress` in `assets/pages.js`.

## Purpose

Public entry points in a single view: which controller (Nginx, Traefik or Caddy) serves which hostname, how traffic reaches it, and where each path goes.

## Layout

- KPIs: ingresses (server vs cluster), routes per ingress, days left per certificate, requests/s.
- Left: compact controller list grouped by Forge instance and by cluster (engine tile, name, status dot, engine · nodes, routes count, traffic sparkline).
- Right: selected controller header (engine, name, status, Reload, Settings, facts) and tabs:
- Routes: nested by host (TLS days, DNS) → path rules → upstream chips (service:port with environment, or raw ip:port; weight badge for canaries) and options.
- Upstreams: each pool with its members (replica, node, address, health, weight, traffic share, active connections, Drain).
- Load balancing: In front of the controller (single node / floating VIP / active-active / external LB; instances with role, health, weight, req/s, share; health probe) and Behind it (algorithm with the engine's directive, health checks, passive checks, retries, slow start, timeouts, keep-alive, sticky sessions).
- Certificates and generated config (read-only Monaco, engine syntax).

## Data

- Controllers (scope, engine, nodes, ports, TLS mode, HA/VIP), routes, pools with resolved members, certificate status, metrics.

## Interactions

- Add ingress drawer: Forge instance or cluster nodes; node list hides choice for nodes already serving 80/443 through another ingress (shown disabled with the reason); engine; ports; certificate method; HA.
- Route drawer: hostname, TLS, redirect, then a card per path rule:
  - a numbered header with the path and a remove button;
  - **Endpoints**: target, port and weight columns, a remove button per row, and Add endpoint (a new endpoint starts at weight 10, for canaries); a rule keeps at least one endpoint;
  - **Load balancing** and **Health check** overrides, labelled; "Custom path…" reveals a path field;
  - **Options** as toggle chips (strip prefix, websockets, sticky, compress, basic auth, rate limit, CORS, max body, timeout) with a check mark when on and a hover hint;
  - Add path rule appends a numbered card; a route keeps at least one rule. Delete asks for confirmation; Save & reload.

## States

- DNS mismatch: warning in the controller header naming the record.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] domains.html redirects here.
- [ ] Every button in the route drawer is styled: option chips, add or remove endpoint, add or remove path rule.
- [ ] Reload never drops connections; the UI says so after save.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
