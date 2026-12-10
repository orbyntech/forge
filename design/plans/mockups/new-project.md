# New project

**Mockup:** [new-project.html](new-project.html) · **Route:** `/projects/new` · **Sidebar:** Projects

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.["new-project"]` in `assets/pages.js`.

## Purpose

Create a whole application at once, either with a guided form or by writing forge.yml. The two stay in sync.

## Layout

- Header toggle: Guided | forge.yml (also #yaml in the URL).
- Guided: Project (name, owner team, description, start from: web app stack / empty / import repo); Environments (one row per environment with a target-cluster dropdown); Services table (name, type container/native install, image or package, node group, replicas for production); sticky Summary with a capacity check.
- forge.yml: Monaco editor (YAML) + 'What this creates' preview card.
- Footer: Cancel, Preview plan, Create project.

## Data

- Clusters with mode and node groups; templates; capacity per group.
- Submit = one job that creates environments and services; show the job.

## Interactions

- Switching tabs regenerates YAML from the form (and parses YAML back into the form).
- Validation errors point to the YAML line or the form field.
- Database rows can switch between container and native install.

## States

- Capacity check fails: summary shows which group lacks CPU/memory and by how much.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] A WorkPilot-style project (api, ui, worker, scheduler, redis, rustfs, postgres, migrations) can be created in one go on a native cluster.
- [ ] forge.yml round-trips without losing fields.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
