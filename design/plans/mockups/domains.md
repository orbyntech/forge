# Domains (redirect)

**Mockup:** [domains.html](domains.html) · **Route:** `/domains → /ingress` · **Sidebar:** —

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.domains` in `assets/pages.js`.

## Purpose

Old 'Domains & TLS' page; now redirects to Ingress.

## Layout

- Meta refresh to ingress.html.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Old links keep working.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
