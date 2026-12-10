# Secrets & registries

**Mockup:** [secrets.html](secrets.html) · **Route:** `/secrets` · **Sidebar:** Secrets & registries

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.secrets` in `assets/pages.js`.

## Purpose

Encrypted values and image registries.

## Layout

- Header actions: Registry, Secret.
- Tabs: Secrets (key with lock, masked value + audited reveal, scope, used by, updated) · Registries (host, user, status, used by, Test).

## Data

- Vault items (no values), registries.

## Interactions

- Secret drawer: key (auto upper-case), value (multi-line), scope, expose as env or file, rotation reminder.
- Registry drawer: provider presets (Docker Hub, GHCR, GitLab, ECR, Harbor, other) fill the URL; username, token, scope, insecure toggle; Test login.

## States

- Registry auth failed: red status with Test.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Table action buttons are icon-only at medium widths (label hidden, tooltip kept).
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
