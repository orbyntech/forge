# Container

**Mockup:** [container.html](container.html) · **Route:** `/nodes/:nodeId/containers/:containerId` · **Sidebar:** Nodes

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.container` in `assets/pages.js`.

## Purpose

One Docker container on one node: is it healthy, what does it use, what is it connected to, and which service owns it. It has the same structure as the [service](service.md) page. Opened from a row on [Docker](docker.md) or on a node's Docker tab.

## Layout

- Header: tile in the project's colour, Docker name, state; below it the kind (or Unmanaged), image, short container ID with copy, and when it started or stopped. Actions: Stop or Start, Restart, Terminal | Logs (button group: open the bottom dock), Remove.
- Banners: exited (exit code and when), restart loop (count and last exit code), unmanaged (Adopt).
- Tabs: Overview · Logs (a console, fixed to this container) · Environment · Labels.
- Overview, left: CPU, Memory and Network KPIs with mini charts; Resource history (1h, 6h, 24h, 7d); Mounts.
- Overview, right: Details (service, environment, node, health, restart policy, started, created, PID); Ports; Networks with the container's IP on each.

## Data

- `docker inspect` through the agent, live stats, and the per-minute history from the analytics database.
- The agent's inspect answer carries the mount type and read-only flag, and the IP per network. Older agents do not send them.
- The entrypoint and command are not shown: their arguments can hold passwords, so they stay on the node.
- The owner is matched on the compose project name, which is `forge-<environment>-<stack>`, not on the bare stack name.

## Interactions

- Logs opens on whatever exists. Both stored and live output show as a console: oldest line first, on the newest line until you scroll up, coloured by level or by the terminal colours in the line. When Forge does not store it, the tab shows the live lines from the node straight away, with a note that says why; it never opens on an empty "No stored logs" box.
- There is no Shell tab: Terminal opens the bottom dock, as on the service page.
- Stop, Restart and Remove ask for confirmation and say what is affected. Remove states that volumes are kept.
- Environment lists names only. Reveal values needs permission and is audited. Values are changed on the service, not here.
- Labels filter by who set them: Forge, Compose or the image.

## States

- Running: `container.html?id=w3.1`. Any container can be previewed in another state with `&state=exited` or `&state=restarting`.
- Exited: KPIs show a dash, Start replaces Stop, Terminal is disabled.
- Unmanaged: `container.html?id=portainer_agent`.
- Logs not stored: `container.html?id=w3.1&logs=off#logs` (collection off for the service, with a button to turn it on). Stack and unmanaged containers always show this state, because only services can be marked for collection (D-191).
- Node offline: actions are disabled and one empty state links to the node.
- Not found: an empty state links back to Docker.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Mount rows stack on phones: type and mode first, then source and destination.

## Acceptance

- [ ] A container of a Forge service or stack always shows its owner.
- [ ] An unknown value is shown as unknown, never as "?".
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
