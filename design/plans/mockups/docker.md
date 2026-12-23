# Docker

**Mockup:** [docker.html](docker.html) · **Route:** `/docker` · **Sidebar:** Docker

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.docker` in `assets/pages.js`.

## Purpose

Portainer-style view of containers, images, volumes and networks on every Docker node (via the docker CLI through agents).

## Layout

- Tabs (each a table nested by node): Containers (state, image, ports, CPU, memory, owning service or Adopt, logs/exec/restart) · Images (in use/unused, Prune) · Volumes (attached/orphan, Back up) · Networks.

## Data

- docker ps/images/volume/network output per node.

## Interactions

- A container row opens its [container](container.md) page.
- Adopt turns an unmanaged container into a Forge service (drawer to pick an environment).

## States

- Node unreachable: its group header shows offline and rows are greyed.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Node filter and nesting work on all four tabs.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
