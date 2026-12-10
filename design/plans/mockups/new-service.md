# New service

**Mockup:** [new-service.html](new-service.html) · **Route:** `/services/new` · **Sidebar:** Services

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.["new-service"]` in `assets/pages.js`.

## Purpose

Four-step wizard to add a service to an environment.

## Layout

- Steps bar (number, title, sub-title).
- Main card + side guide (what this type does, environment, cluster, scheduler).
- Sticky footer: Cancel, step counter, Back, Continue / Create & deploy.
- Step 1 Type: container image, compose stack, from Git, database, Linux daemon, Windows service.
- Step 2 Where: environment; for databases choose container vs installed by Forge; node group + replicas/spread/max per node for containers, node picks for native.
- Step 3 Configure: per type (image/port/domain/volume/variables; compose in Monaco; repo/branch/build; engine/volume/backups; package/user/data dir; artifact/exe/log-on).
- Step 4 Review: YAML (Monaco) + the commands Forge will run.

## Data

- Environments, clusters, node groups and nodes, registries, templates.

## Interactions

- Query params: ?env=…, ?k=<type>.
- Windows service on a cluster without Windows nodes shows a blocking hint.

## States

- Image not found: inline error under Image with the registry response.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Review shows the exact docker/systemctl/sc.exe commands.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
