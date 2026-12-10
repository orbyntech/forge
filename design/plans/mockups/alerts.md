# Alerts

**Mockup:** [alerts.html](alerts.html) · **Route:** `/alerts` · **Sidebar:** Alerts

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.alerts` in `assets/pages.js`.

## Purpose

Same model as the wired console: rules raise alarms; policies route alarms to channels; silences mute; delivery history shows every message.

## Layout

- KPIs: firing per day, times fired per rule, deliveries breakdown, time to resolve.
- Tabs: Alarms · Rules · Policies · Channels · Delivery history · Silences.

## Data

- Existing alerts API: alarms, rules, policies, channels, deliveries (status, attempts, error), silences.

## Interactions

- Alarm row → drawer: timeline (fired, notified, acknowledged, resolved) + notifications; Acknowledge, Silence 1h.
- Rule drawer: name, condition kind (Number / State), subject, compare + threshold (latest or window average) or state is/is not one of, When (at once / for a duration / repeatedly in a window / any spike in a window) with its window fields, applies to (workspace, cluster, environment, nodes, services), severity, 24h preview; note that policies decide notification.
- Policy cards show Match → Timing → Send to; policy drawer: lowest/highest severity, from scope, channels, hold, minimum spacing, repeat, send when resolved.
- Channel drawer: kind (Email: people + addresses + subject prefix + 'sent through' SMTP; Webhook: URL, sign requests, signing secret from vault, JSON template in Monaco; Slack-compatible: incoming webhook, mention), enabled, Send test.
- Delivery row → drawer with attempts and error help; Retry for failed.
- Silence drawer: matchers (field is one of / is not one of), starts, ends, note; End now, Extend.

## States

- Channel last delivery failed: red badge on the card.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Every tab is a table or card list with the shared filter bar where it is a table.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
