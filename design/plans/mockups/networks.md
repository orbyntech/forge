# Networks

**Mockup:** [networks.html](networks.html) · **Route:** `/networks` · **Sidebar:** Networks

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.networks` in `assets/pages.js`.

## Purpose

How nodes and node groups connect on every network.

## Layout

- KPIs: host networks, links, links down, mesh latency.
- Tabs: Map (bus diagram: a line per network, a box per node coloured by group, drops for each interface; cluster dropdown) · Group matrix (per cluster) · Node links (nested by network) · Host networks.

## Data

- Host networks (kind, CIDR), interfaces per node, pairwise probe results (ok, latency, loss, reason).

## Interactions

- Probe now runs a round on all nodes.
- Matrix cells: tooltip with links up/down.

## States

- A network with a failing link shows a red count on its group header.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Map scrolls horizontally on small screens instead of shrinking text.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.

## Map style (slim, animated)

- Each network is a thin line (1.6 px), with its name and CIDR stacked on the left.
- Each node is a 22 px pill: a status dot (green, amber pulsing, or red) and its name. The border is the node group colour, dashed when the node is offline.
- Node-to-network drops are 1 px dotted lines; each junction is a small ring.
- **Animation:**
  - Dashes flow along each network, each at its own speed.
  - Dots trickle down each drop.
  - On load, the networks draw in from left to right and the nodes fade in one after another.
  - Drops from offline nodes pulse red.
- Hovering a node dims the others and highlights its own links.
- With reduced motion turned on, all animation stops.
