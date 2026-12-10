# Overview

**Mockup:** [index.html](index.html) · **Route:** `/` · **Sidebar:** Overview

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.index` in `assets/pages.js`.

## Purpose

The landing page after sign-in: what is running, what changed, and quick ways into the work. It holds no problem list; problems live on Alerts and on each object's page.

## Layout

- Page header: greeting with the user's name; actions Templates and New project.
- KPI row (4): Services running/total with Fleet CPU · 24h; Nodes online/total with Fleet memory · 24h; Deploys today with Deploys per hour (red = failed, amber = rolled back); Open alerts with Open alerts per day.
- Left column: Applications launcher (tiles, see apps), Projects (cards with environments and health), Clusters (mode, node groups, load sparkline).
- Right column: Recent deployments timeline, Quick start links.

## Data

- Counts: services by status, nodes by status, deploys today, open alarms.
- Time series: fleet CPU/memory (24h, 1h buckets), deploys per hour, open alarms per day.
- Projects with environments and a worst-status roll-up; clusters with node groups.
- Applications pinned for this user (see apps).

## Interactions

- Every card and name links to its page.
- KPI charts show a tooltip on hover (time + value + note).
- Application tiles open app.html?id=…; the Add app tile opens Applications.

## States

- Empty workspace: Projects shows a single 'Create your first project' card; KPIs show 0 with flat charts.
- Loading: skeleton KPI cards; never block the whole page.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] No 'Needs attention' card.
- [ ] Each KPI chart has a caption that names the metric and window.
- [ ] Applications grid wraps to 3 columns on phones.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
