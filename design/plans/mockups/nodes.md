# Nodes

**Mockup:** [nodes.html](nodes.html) · **Route:** `/nodes` · **Sidebar:** Nodes

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.nodes` in `assets/pages.js`.

## Purpose

Every machine running the agent, nested by cluster and node group.

## Layout

- KPIs: online, degraded, offline, agent updates.
- Table nested Cluster › Group: node (OS icon, IP), status, CPU/memory/disk meters, networks (chips), replicas, agent version.

## Data

- Nodes with metrics, interfaces, agent version.

## Interactions

- Add node drawer: OS, cluster, node group, install command with a single-use token, waiting state.

## States

- Offline node rows stay visible with a red status.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] #add opens the drawer.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
