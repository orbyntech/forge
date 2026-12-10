# Jobs

**Mockup:** [jobs.html](jobs.html) · **Route:** `/jobs` · **Sidebar:** Jobs

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.jobs` in `assets/pages.js`.

## Purpose

Every change runs as a durable job.

## Layout

- Table: id, kind, target, status, current step, started by, started, duration.

## Data

- Jobs with steps.

## Interactions

- Row → drawer with the step timeline; Retry (failed) or Cancel (running/queued).

## States

- Running jobs pulse.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Paginated; facet by kind and starter.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
