# Templates

**Mockup:** [templates.html](templates.html) · **Route:** `/templates` · **Sidebar:** Templates

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.templates` in `assets/pages.js`.

## Purpose

Ready-made services and full stacks.

## Layout

- Full stacks: gradient feature cards (web app stack like WorkPilot, observability, .NET on Windows) with their services as chips and Use this stack.
- Catalogue: filter bar (search, category pills with icons and counts, type dropdown) + cards (icon, name, category, version, installs, popular badge, description, kinds, Deploy on hover).

## Data

- Template catalogue with versions and supported kinds.

## Interactions

- Card or Enter → deploy drawer (environment, name, run as container or native for databases, node group, backup).
- Use this stack → new-project prefilled.

## States

- No match: card spanning the grid with an empty state.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Deploy button is reachable by keyboard and visible on touch devices.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
