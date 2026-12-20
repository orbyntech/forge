# Project

**Mockup:** [project.html](project.html) · **Route:** `/projects/:id` · **Sidebar:** Projects

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.project` in `assets/pages.js`.

## Purpose

One application: its environments, services, config as code, activity, variables and access.

## Layout

- Header: project tile + name, description; actions Environment (drawer), Service.
- KPIs: Environments (segmented bar per environment), Services (CPU of all services · 24h), Replicas (replica count · 24h step chart with scaling events), Deploys (per day, red = a failure).
- Tabs: Environments (cards: mode badge, cluster, scheduler, services with replicas and status) · Services (nested by environment) · forge.yml (Monaco, Download, Apply with diff confirm) · Activity · Shared variables (variables editor, project scope) · Access (members with a per-project role dropdown).

## Data

- Project, environments, services; metrics series; deploy history; variables; role bindings.

## Interactions

- New environment drawer: name, target cluster, copy services from, protected, preview expiry.
- Apply forge.yml: confirm modal that lists the changes; runs as one job.

## States

- Project with no environments: Environments tab shows the New environment call to action.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] KPI charts explain themselves via captions and tooltips; no ring or dot widgets.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
