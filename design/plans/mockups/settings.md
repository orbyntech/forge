# Settings

**Mockup:** [settings.html](settings.html) · **Route:** `/settings` · **Sidebar:** Settings

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.settings` in `assets/pages.js`.

## Purpose

Instance-wide configuration.

## Layout

- Tabs: General · Branding · Security · Email (SMTP) · Logging · Backups · Updates · Plugins.

## Data

- Instance settings; SMTP; branding; logging store.

## Interactions

- Branding: product name, tagline, logo upload, browser title, login message, accent presets + custom colour, hide 'powered by'; live preview (sidebar + login); Apply changes the shell everywhere.
- Email (SMTP): provider presets (custom, Google Workspace, Microsoft 365, Amazon SES, SendGrid, Mailgun, Postmark) set host/port/security; security None/STARTTLS/TLS; auth method; timeout; username; password (encrypted); verify certificate; HELO name; sender (from name/address, reply-to, BCC); Send a test with the SMTP conversation shown.
- Logging: storage engine DuckDB (embedded, default) / chDB (embedded ClickHouse) / ClickHouse (external servers, database, cluster, user, password from vault, TLS, batching), Test, Switch with a copy job; retention per level and size cap; collection on this Forge instance (each source On for all services / Off for all; services can override in Service › Settings › Logging); ingest keys; current store stats with ingest-rate and size charts.

## States

- SMTP test failure shows the failing step in the conversation log.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Switching the log engine never loses new events; the copy runs in the background.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
