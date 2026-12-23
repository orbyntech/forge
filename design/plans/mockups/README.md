# Console redesign mockups

**Implementation specs:** every page `x.html` has a matching `x.md` next to it
(purpose, layout, data, interactions, states, acceptance). Shared pieces are in
[_components.md](_components.md).

Static, clickable mockups of the Orbyn Forge console. Open `index.html` in a
browser; no build or server is needed. All data is mock data in
`assets/data.js`. The Monaco editor loads from a CDN; offline, a plain editor
with line numbers takes its place.

## Model

- **Project → Environment → Service.** WorkPilot is the worked example. Its
  production environment has api, ui, worker, scheduler, redis, rustfs,
  postgres and a migrations one-shot. Its staging postgres is installed natively
  by Forge instead of running as a container.
- **Service kinds:** container, compose stack, Linux daemon (systemd, its own
  user), Windows service.
- **Clusters and node groups.** A cluster is split into node groups (for
  example `app` and `data`).
  - Containers and stacks are placed on a group, with replicas, spread, max
    per node and constraints.
  - Daemons and Windows services are placed on specific nodes.
- **Native and Swarm both get the same placement and scaling controls.**
  - Native: the Forge scheduler places replicas, runs rolling updates and moves
    replicas off failed nodes, all through the docker CLI, systemd or the
    Windows service manager.
  - Swarm: Docker schedules the replicas through `docker service`.
  - A native cluster can be migrated to Swarm. Swarm cannot be migrated back to
    native.
- **Networks.** Every node lists its interfaces and the host networks they are
  on (LAN, VLAN, public, forge-mesh). The UI shows probed connectivity
  node-to-node and group-to-group on each network, a map of all the networks,
  and the Docker networks on each node.

## UI rules

- **Forms.** Short forms open in a 440px right drawer. Long forms (new project,
  new cluster, new service) get their own page.
- **Guides.** An (i) icon next to a title opens a short guide in a popover.
- **Tables.** Every list uses one table component with:
  - search (press `/` to focus it);
  - status pills with counts;
  - a Filters pop-over with multi-select facets and counts, shown as removable
    tokens;
  - a View pop-over for columns, density, and nested or flat layout;
  - sortable columns and pagination (10, 25 or 50 rows).
  On phones, rows turn into cards.
- **Nested tables.** Rows are grouped Project › Environment (services), Cluster
  › Group (nodes), Network (links) or Node (Docker). Groups collapse, and each
  group header shows a count and a status summary.
- **Nested multi-select.** The service picker on the log pages works like the
  current console's TreeMultiSelect: Project › Environment headers select or
  clear everything under them (with a partial state), and services expand to
  show their nodes.
- **Logs** keep the current Seq style:
  - `Text` or `Property="value"` search;
  - level pills with counts;
  - a histogram stacked by level, where clicking a bar zooms in;
  - rows with a level stripe and highlighted property values;
  - expanded rows with the exception, the properties and an "= filter" action;
  - live tail.
- **Dropdowns.** Every `<select>` is replaced by a styled dropdown, with a
  filter box when there are more than 8 options.
- **Editors.** YAML, JSON and files open in Monaco: forge.yml for projects,
  YAML for services, compose files, cluster.yml, and the node file browser.
- **Projects** can be set up in the guided form or as forge.yml.
- **Phone.** Off-canvas menu, a back button, a bottom nav with a central "+"
  button, and full-width drawers.

## Pages

`index`, `login`, `projects`, `new-project`, `project`, `environment`,
`services`, `service`, `new-service`, `templates`, `clusters`, `new-cluster`,
`cluster`, `nodes`, `node`, `networks`, `docker`,
`container`, `ingress` (`domains` redirects there), `logs`, `alerts`,
`jobs`, `audit`, `team`, `access` (App access: single sign-on into app UIs and database clients), `launch` (the new-tab sign-in page on the gateway origin), `secrets`, `settings`.

Press **Ctrl+K** to jump to anything.

## Self-test

Add `?selftest=1` to any page URL. After load it clicks through every tab,
filter, pager, group header, dropdown, info tip and log row. It then writes the
result to `body[data-selftest]`: any JS errors, and whether the page overflows
sideways.

Headless Chrome windows can't be narrower than about 500px. For a true phone
width, load the page in a 390×844 iframe.

## Files

- `assets/app.css`: design tokens and component styles.
- `assets/data.js`: mock data. It uses placeholder names and RFC 5737
  addresses only.
- `assets/ui.js`: the shell and the shared components: `table`, `treeSelect`,
  `logView`, `editor`, `tabs`, `drawer`, `popover`, `info`, the styled
  dropdown, the command palette and the self-test.
- `assets/pages.js`: one renderer per page.

## Ingress

The "Domains & TLS" page is now **Ingress**, in one view:

- **Controllers (left).** Each controller runs Caddy, Traefik or Nginx, either
  as the default on the Forge server or as a dedicated controller on chosen
  nodes of a cluster (optionally HA with a virtual IP).
- **Routes (right).** A nested table: hostname → path rules → one or more
  internal endpoints. An endpoint is a Forge service (its healthy replicas) or a
  raw `ip:port`, with weights for canaries and options such as strip prefix,
  websockets and basic auth.
- **Certificates** for the selected controller.
- **Generated config** in the engine's own syntax, read-only in Monaco.

Adding a controller and editing a route both open in drawers.

## Tables: column order

In Flat layout, the View menu lets you reorder columns by dragging them or with
Alt+↑/↓. Nested layout keeps the default order, because the first column
carries the tree.
