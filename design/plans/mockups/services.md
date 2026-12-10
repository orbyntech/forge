# Services

**Mockup:** [services.html](services.html) · **Route:** `/services` · **Sidebar:** Services

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.services` in `assets/pages.js`.

## Purpose

Every workload in the workspace, nested by project and environment.

## Layout

- KPIs per kind (container, compose stack, Linux daemon, Windows service).
- Shared service table, nested Project › Environment; group headers show health and the cluster/mode badge right after the label.

## Data

- Services with status, kind, replicas, placement, CPU/memory, last deploy.

## Interactions

- Facets: Type, Project, Environment, Node group, Cluster.
- Flat layout allows column reordering; nested pagination keeps environments whole.

## States

- Filters match nothing: empty row with Clear filters.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Pages never split an environment unless it is larger than the page size (then it is marked 'continued').
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
