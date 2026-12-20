# Environment

**Mockup:** [environment.html](environment.html) · **Route:** `/projects/:id/env/:env` · **Sidebar:** Projects

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.environment` in `assets/pages.js`.

## Purpose

One environment of a project: its services and where their replicas run.

## Layout

- Environment switcher (pills for each environment + add).
- Header: path, cluster link + mode + scheduler, network name; actions Redeploy, Promote, Service.
- Protected banner when protected.
- Tabs: Services (Cards | Table | Placement map) · Variables · Deployments · Domains · Logs (Seq view scoped to the environment) · Settings (target cluster, protected, auto-deploy, danger zone).

## Data

- Environment, services, cluster node groups and nodes, replica placement, variables, deploys, routes, logs.

## Interactions

- Placement map: one card per node group, a box per node with CPU and the replicas on it.
- Promote opens a diff (staging → production) before applying.

## States

- No services: an 'Add a service' dashed card.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] A service card shows replicas, node group or nodes, last deploy and a CPU sparkline.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
