# Shared components

These are the building blocks every mockup page uses. The page specs refer to
them by name. Build each once in `src/console` and reuse it. The mockup
reference implementation is `assets/ui.js`, and the styles are in
`assets/app.css`.

## Design tokens

- **Theme.** Ocean light is the default; dark is `html[data-theme="dark"]`.
  The token names match `src/console/src/styles.css`: `--accent`,
  `--accent-2`, `--ok`, `--warn`, `--bad`, `--line`, `--panel`, `--panel-2`,
  `--muted`, `--faint`.
- **`--grad`.** Accent-to-accent-2 gradient, used by primary buttons, the
  active tab underline, the active pager button and switches.
- **Radius and depth.** Cards use 14px, inputs 9px and pills 20px. `--shadow`
  is soft and layered. Popovers and drawers use `--shadow-lg`.
- **Status vocabulary.** Defined once in `TONE`, so a colour means the same
  thing everywhere:
  - green: running, online, healthy, success, valid;
  - amber: degraded, queued, pending, warning;
  - red: failed, offline, unhealthy, critical, denied;
  - blue: deploying, info.

## Shell

- **Sidebar.**
  - Sticky brand block at the top. Its name, tagline and logo come from
    Settings › Branding.
  - Grouped navigation: Workloads, Infrastructure, Traffic, Observe, Admin.
  - A thin scrollbar that only shows on hover.
  - On phones (≤760px) it becomes an off-canvas drawer, opened with the menu
    button.
- **Top bar.**
  - Breadcrumbs. On phones only the last crumb shows, plus a back button.
  - A search button that opens the command palette (also Ctrl/Cmd+K).
  - "+", which opens New service.
  - Alerts bell, with a red pip when anything is open.
  - Account button (avatar, name, role). It opens the account menu: profile,
    Security & MFA, API tokens, preferences, theme toggle, team, docs, sign out.
- **Phone bottom nav.** Home, Projects, a central "+" button, Nodes, Logs.

## Page header (`phead`)

- **Content.** Title, an optional (i) guide, a one-line description, then the
  actions on the right.
- **Phones.** The actions wrap below the title and stretch to full width.

## KPI card (`kpi`)

- **Content.** Icon, label, value and sub-line, plus an illustration on the
  right.
- **Illustrations** always name what they show, in a caption such as
  "CPU · 24h":
  - `mini` area/step chart: smooth area with a gradient fill. Hovering shows a
    crosshair, a marker and a compact tooltip with time, value and an optional
    note.
  - `minibars`: bars with a per-bar colour and a hover tooltip.
  - `segbar`: a breakdown with a legend.
- **Don't use rings or dot grids.** They were removed because their meaning
  was unclear.

## Data table (`table`)

One component for every list.

- **Filter bar.**
  - Search (press `/` to focus).
  - Status quick filter: pills with counts.
  - Filters popover: multi-select facets with counts. Active filters show as
    removable tokens, plus "Clear all".
  - View popover:
    - layout: Nested or Flat;
    - density: comfortable or compact;
    - columns: show or hide.
  - Page actions.
- **Column reordering** works only in Flat layout: drag with the mouse, or use
  Alt+↑/↓. Nested layout keeps the default order, because the first column
  carries the tree indent.
- **Nested layout (`groupBy`).**
  - Collapsible group header rows, e.g. Project › Environment.
  - The count and any badges sit right after the group label.
  - An expand/collapse-all button.
  - Rows are sorted by group path first, then by the chosen column.
- **Pagination.**
  - 10, 25 or 50 rows per page.
  - Nested pagination is group-aware: each page holds whole groups up to the
    row target. A group larger than a page gets pages of its own, and its
    header shows "continued" on the next page.
  - The pager says how many groups are on the current page.
- **Responsive.** The filter bar adapts to the table's own width (container
  queries):
  1. **Wide:** one row.
  2. **≤1180px:** icon-only buttons, status counts hidden, and the status pills
     scroll with a fade at the edge.
  3. **≤720px:** two rows, search and tools on top, status pills below.
  4. **Phone:** rows become two-column cards, with column labels taken from the
     headers.

## Nested multi-select (`treeSelect`)

This replaces the console's existing TreeMultiSelect.

- **Structure.** Project › Environment headers select or clear everything under
  them, and show a partial state when only some children are selected. Each
  service is a checkable row that expands to show its nodes.
- **Popover.** A search box at the top, and Select all / Clear at the bottom.

## Searchable dropdown

- **Scope.** Every `<select class="input">` is replaced by a button and a
  listbox popover. The native select stays in the DOM as the value holder, so
  `change` events still fire.
- **Search box on every dropdown**, whatever the number of options. It is
  focused on open (not on phones, so the keyboard does not cover the list).
  Matches are highlighted; with no match the list says so.
- **Keyboard.** Arrow keys move, Enter picks, Esc closes only the dropdown (an
  open drawer stays). Typing a letter on the closed button opens it with that
  letter already in the search box.
- **Multi-select** uses checkboxes, stays open while picking, and has All and
  None buttons that act on the filtered options.
- **Width** is at least the button's width and never less than 240px.

## Seq-style log view (`logView`)

- **Search.** `Text` or `Property="value"`, run with Enter.
- **Controls.** Service tree select, a Source & node popover, time range, and a
  Live toggle.
- **Level pills** with counts (VRB, DBG, INF, WRN, ERR, FTL).
- **Histogram** stacked by level. Clicking a bar zooms into that slice.
- **Event rows:**
  - a level stripe and a level chip;
  - property values highlighted in the message;
  - the origin: service, container, @node and source;
  - an expanded row shows the message, the exception, a property grid and
    "= filter" on any property;
  - a day separator between days.

## Editor (`editor`)

- **Engine.** Monaco (the VS Code editor) for YAML, JSON, SQL, ini, Caddyfile
  and compose files.
- **Toolbar.** A file tab, the language, Format and Copy.
- **Offline.** Falls back to a textarea with line numbers. In the product,
  bundle Monaco locally instead of loading it from a CDN.

## Overlays

- **Drawer.** From the right, 440px by default; full width on phones. Use it
  for short forms and details.
  - **Resizable.** Drag the left edge (380px up to the window width less
    96px). Arrow keys on the focused edge step 40px; Home and End go to the
    widest and narrowest. Double-click the edge to reset. A header button
    toggles between the default and a wide 820px. The width is remembered per
    browser (`forge-drawer-w`) and applies to every drawer.
  - **Adaptive content.** The drawer body is a size container (`drw`):
    under 400px every field grid becomes one column; from 700px top-level
    fields go label-left, control-right, choice cards and node checklists use
    two columns, and the route endpoint grid widens.
  - Phones have no drag handle or width button; the drawer stays full width.
- **Long forms** get their own page: new project, new cluster, new service.
- **Confirm modal.** Destructive and important actions only. Phrase the button
  as the verb, e.g. "Delete" or "Migrate".
- **Popover.** For filters, the view menu, the account menu and dropdowns.
  Closes on an outside click or Esc.
- **Info tip `(i)`.** A short guide popover. Write it in plain language, at
  most a few sentences or one list.
- **Toast.** Bottom right; above the bottom nav on phones.

## Command palette

- **Opens** with Ctrl/Cmd+K or the top-bar search.
- **Covers** projects, environments, services, nodes, node groups, clusters and
  actions.
- **Keys:** ↑↓ to move, ↵ to open, Esc to close.

## Self-test

- **Run.** Add `?selftest=1` to any page URL.
- **What it does.** Clicks every tab, filter, pager button, group header,
  dropdown, info tip and log row; switches to Flat; moves a column with the
  keyboard; and checks the header order changed.
- **Result.** Written to `body[data-selftest]`: any JS errors, and whether the
  page overflows sideways.

## Bottom dock (console)

One panel docked to the bottom of the page holds every terminal and log session. It is opened by a service's **Terminal** and **Logs** buttons, or by a node's **Terminal ▾** account picker. API: `U.dock.open({ kind: "term" | "logs", title, targets, prompt, banner, ssh })`.

- **Layout (IDE style):** one 40 px header, the active session filling the panel, a session list on the right, and a 22 px status bar.
- **Header:**
  - On the left, the active session: kind icon, name, status dot and session count. Clicking it toggles the session list.
  - The active session's tools sit inline (see below).
  - On the right: New session (+), split view (with two or more sessions), show/hide session list, then minimise, maximise and close all. Double-clicking the header maximises the panel.
- **Session list:** 232 px wide, grouped into Terminals and Logs with counts. Each row shows:
  - a kind icon, coloured for exec, SSH or logs;
  - the name, with the target underneath;
  - a status dot (connected, connecting and pulsing, live, or paused);
  - a close button on hover.

  The active row has an accent bar, and in split view the second visible session is outlined. At the bottom are **Terminal** and **Log tail** buttons that open a new session on the same target. Visibility is remembered in `forge-dock-list`. On phones the list is hidden and opens as an overlay from the header.
- **Active-session tools (in the header):**
  - **Terminal:** a target picker (a replica, or the node and its IP), a shell picker (sh/bash/ash, bash/zsh/sh over SSH, or pwsh/powershell/cmd on Windows), the connection status with an elapsed timer, and the transport and latency. Buttons: Copy selection, Clear (Ctrl+L), Reconnect, Download transcript.
  - **Logs:** a target picker (all replicas or one), a filter box that highlights matches, a level selector (All, INF, WRN, ERR), and toggles for Follow, Wrap and Timestamps. It shows "N of M lines" and has Pause/Resume, Clear and Download .log.
- **Body:**
  - Terminals use xterm.js, with a fallback input line if the CDN fails, and a 5000-line scrollback.
  - Logs show the timestamp, a level chip, the source replica and the message; warnings and errors are tinted.
  - **Split view** shows the current session and the next one side by side, each under a slim title strip. Clicking a pane focuses it, and the header tools switch to that session.
- **Status bar:** state, kind and target, the terminal size (cols×rows), shell and encoding (or the line rate for logs), "recorded · audited" (or "read access"), and the Ctrl+` hint.
- **Keyboard:**
  - Ctrl+` minimises or restores the panel.
  - Ctrl+= and Ctrl+− change the font size (10–18 px, saved in `forge-dock-fs`).
- **Resize:** drag the top edge (saved in `forge-dock-h`). The panel keeps 1000 log lines per session. Sessions survive switching tabs on the page.
- **Phone:**
  - The panel spans the full width.
  - Tab subtitles, the brand and split view are hidden.
  - Toolbars scroll sideways, and toolbar metadata hides below 640 px of pane width (container query).
- **Security:** every session goes through the agent. Terminal sessions are recorded in the audit log, and secrets in output or the environment are masked.

## Account menu

The account menu sits at the top right of the header (avatar, name and role).

- **Items:**
  1. Profile, Security & MFA, API tokens, Preferences.
  2. Theme toggle.
  3. Team & access, Documentation.
  4. Sign out.
- **Replaces** the old org switcher in the sidebar, which was removed because
  search covers the same job.
