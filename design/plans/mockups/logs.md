# Logs

**Mockup:** [logs.html](logs.html) · **Route:** `/logs` · **Sidebar:** Logs

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.logs` in `assets/pages.js`.

## Purpose

Seq-style search across every service's events.

## Layout

- Shared logView with the service tree select (Project › Environment › Service › nodes).

## Data

- Events from the logging store (see Settings › Logging): level, timestamp, message template + properties, service, node, container, source, exception, trace.

## Interactions

- Alert on this search creates a log-based rule prefilled with the query.

## States

- Logging disabled: empty state with a link to Settings › Logging.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Property queries (Name="value") and level pills combine; histogram zoom filters the list.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
