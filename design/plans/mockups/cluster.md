# Cluster

**Mockup:** [cluster.html](cluster.html) · **Route:** `/clusters/:id` · **Sidebar:** Clusters

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.cluster` in `assets/pages.js`.

## Purpose

One cluster: topology, node groups, nodes, services, scheduling, networking, migration.

## Layout

- KPIs: nodes, CPU, memory, services.
- Tabs: Topology (placement map) · Node groups (cards: labels, nodes with CPU, services ×replicas, Drain) · Nodes (nested by group) · Services · Scheduling (defaults + capacity by group) · Networking (group connectivity matrix + environment networks) · Migrate · Settings.

## Data

- Cluster, groups, nodes, services, probe results.

## Interactions

- Add group drawer: name, purpose, labels, nodes.
- Migrate: native → Swarm plan with a danger confirm; Swarm clusters show that migration back is not supported.

## States

- Delete is disabled while environments target the cluster.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Migration explains exactly what will be re-created and that it cannot be undone.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
