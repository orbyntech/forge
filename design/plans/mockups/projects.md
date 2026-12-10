# Projects

**Mockup:** [projects.html](projects.html) · **Route:** `/projects` · **Sidebar:** Projects

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.projects` in `assets/pages.js`.

## Purpose

All projects (applications) with their environments.

## Layout

- Header actions: From forge.yml, New project (both go to new-project).
- Search + view switch: Cards | Nested table.
- Cards: name, owner, description, one row per environment (protected lock, service count, health), footer counts (containers vs native).
- Nested table view = the shared service table grouped Project › Environment.

## Data

- Projects, environments, services (status, kind).

## Interactions

- Card → project page. Nested table supports all table features.

## States

- No projects: a single dashed New project card plus a link to templates.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Search filters cards by name and description.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
