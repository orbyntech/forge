# New cluster

**Mockup:** [new-cluster.html](new-cluster.html) · **Route:** `/clusters/new` · **Sidebar:** Clusters

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.["new-cluster"]` in `assets/pages.js`.

## Purpose

Create a cluster: name, scheduling mode, node groups, nodes, networking.

## Layout

- 1 Name (name, region). 2 Scheduling mode: Native (recommended) vs Swarm cards listing what each does, including 'Swarm cannot be migrated back to native'. 3 Node groups table (name, purpose, labels) + Add group. 4 Nodes: enrolled nodes with a group dropdown; managers count for Swarm. 5 Networking & defaults (forge-mesh, service subnet, default spread, failover after).
- Sticky Summary with cluster.yml (Monaco) and Create.

## Data

- Unassigned nodes, existing groups.

## Interactions

- Mode change updates the summary and YAML.

## States

- Swarm with an even number of managers: warning about quorum.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Native clusters support replicas, groups, spread, rolling updates and failover without Swarm.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
