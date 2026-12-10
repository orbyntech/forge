# Team & access

**Mockup:** [team.html](team.html) · **Route:** `/team` · **Sidebar:** Team & access

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.team` in `assets/pages.js`.

## Purpose

Members, tokens and roles.

## Layout

- Tabs: Members (name/email, role, scope, MFA, last active) · Roles (permission matrix, enforced by Cedar).

## Data

- Members, invitations, API tokens, role bindings.

## Interactions

- Invite drawer: email, role, scope (organization/project/environment), require MFA.

## States

- Pending invitation: amber 'invited'.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Owner cannot remove the last owner.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
