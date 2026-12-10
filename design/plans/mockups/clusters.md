# Clusters

**Mockup:** [clusters.html](clusters.html) · **Route:** `/clusters` · **Sidebar:** Clusters

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.clusters` in `assets/pages.js`.

## Purpose

All clusters with their node groups.

## Layout

- Header with New cluster (page) and an (i) explaining Native vs Swarm.
- Cards: mode badge, description, counts (nodes, environments, services), node groups with a health dot per node, scheduler footer.

## Data

- Clusters, node groups, nodes, environments, services.

## Interactions

- Card → cluster page.

## States

- No clusters: a card explaining both modes with New cluster.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Mode details live in the New cluster form and the (i) tip, not as extra cards here.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
