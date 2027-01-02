---
title: Web UI
description: Structure of the React app, data flow and conventions.
sidebar:
  order: 4
---

`src/console` — React 19, TypeScript, Vite, Tailwind CSS, TanStack Query, Radix
primitives.

```sh
cd src/console
npm ci
npm run dev        # http://localhost:55132, proxies /api and /oauth to :55130 (FORGE_API and FORGE_UI_PORT override)
npm run build      # dist/ — serve with ui_dir in forge.toml
npm run lint       # ESLint, then the unused-exports check
npm test           # Vitest unit tests
```

`npm run lint` runs ESLint from `src/console/lint/`, a separate package with
its own `package.json`: typescript-eslint needs TypeScript 6, while the
console builds with TypeScript 7. The first run installs it. The rules are
the recommended JavaScript and typescript-eslint sets plus React's
`rules-of-hooks` and `exhaustive-deps`, all as errors. A suppression names
its reason after `--`:

```ts
// eslint-disable-next-line react-hooks/exhaustive-deps -- reset when the dialog opens
```

The unused-exports check (`lint/unused-exports.mjs`) fails on an export that
no other module imports. `lint/unused-exports.baseline` lists the ones that
were there when the check came in; it only shrinks. When your change makes
one of them used or removes it, delete its line (or run
`node lint/unused-exports.mjs --update`).

`npm test` runs Vitest. Tests sit next to the code as `*.test.ts` and cover
pure logic: formatters, the compose and health-policy codecs, the API
client's step-up retry, chunked uploads and the live-events socket. They run
in Node, without a browser; stub `fetch`, `document` or `WebSocket` with
`vi.stubGlobal` where the code needs them.

## Structure

| Path | Purpose |
| --- | --- |
| `src/api/client.ts` | `fetch` wrapper: same-origin cookies, CSRF header, problem-details errors, MFA step-up retry |
| `src/api/hooks.ts` | Query and mutation hooks shared across areas, and the live-events WebSocket. Each area has its own module next to it (`ingress.ts`, `files.ts`, `stacks.ts`, `passkeys.ts`, `traffic.ts`, …) |
| `src/api/keys.ts` | `keys`, the query keys several areas share and the live-events socket invalidates (`keys.jobs`, `keys.server(id)`, `keys.me`, …). Area-only keys sit in their module's `…Keys` object (`ingressKeys`, `fileKeys`, `stackKeys`). Components never write a key array |
| `src/api/types.ts` | API types, including `ConsoleLine` and `OnboardingNode` |
| `src/app/` | Router (typed `validateSearch` per route), layout, toasts, per-user preferences, step-up, terminals |
| `src/components/ui/` | Primitives, one file per kind (`buttons`, `status`, `layout`, `table`, `form`, `dialogs`, `views`) re-exported by `index.ts`, so imports name `components/ui`: buttons, `CopyIcon`, `CopyButton`, `CopyValue` (click-to-copy value with a trailing copy icon), `Status`, `Badge`, tables, forms, `Modal`, `Drawer`, `Confirm`, `RowMenu`, `PointerMenu` and `useRowMenu` (right-click), `PageCrumb` and `ActionBar` (full-page forms); `ago`, `time`, `duration`, `bytes` |
| `src/components/QueryState.tsx` | `<QueryState q={query} rows={n}>`: the query's `ErrorNote` when it failed, a `Skeleton` of `rows` lines while it loads, else the children (the empty state or the list) |
| `src/components/Boundary.tsx` | `<Boundary label="the files tab" resetKey={…}>` contains a render error to one part: a one-line note with **Try again** instead of the route error. Wraps tab panels and shell drawers; a new `resetKey` clears it |
| `src/components/Pager.tsx` | Client-side paging for long lists: `usePaged(items, { reset })` returns `{ rows, page, pages, pageSize, total, setPage, setPageSize }`; `<Pager paged={…} />` shows **Rows** 10 / 20 / 50, the range (`1–10 of 1,234`) and previous / next, and hides itself at 10 rows or fewer. Pass the filter as `reset` so a new filter returns to page 1. Every table that lists nodes uses it |
| `src/lib/clipboard.ts` | `copyText()`: the only way the console writes to the clipboard. Uses the Clipboard API on secure origins and falls back to `execCommand("copy")` on plain HTTP; returns `false` when blocked so callers can show `COPY_BLOCKED`. Never call `navigator.clipboard.writeText` directly |
| `src/components/SearchSelect.tsx` | Searchable dropdown with the `<select>` props contract; `Select` in `ui/` is this component |
| `src/components/TreeMultiSelect.tsx` | Searchable two-level multi-select (group → leaf, e.g. service → node) with tri-state checkboxes, ARIA tree keyboard support and a `{ groups, leaves }` selection; used by the Logs **Service** filter. Counts carry their unit (`1 service` on a header, `2 nodes` on a group) |
| `src/pages/Projects.tsx`, `Project.tsx`, `Environment.tsx`, `NewProject.tsx` | `/projects` (cards or the nested service table; search `q`, and old `sel=` links redirect), `/projects/$projectId` (tabs **Environments**, **Services**, **Activity**), `/projects/$projectId/env/$envId` (tabs **Services**, **Deployments**, **Settings**; redeploy and promote) and `/projects/new`. Environments without a project live under `/projects/unassigned/env/<id>` |
| `src/api/explorer.ts`, `src/lib/explorerTree.ts`, `src/components/workloads/bits.tsx` | `useWorkloads()` builds the project → environment → service tree and flat rows; `bits.tsx` holds the shared pieces (`ServicesTable`, `ServiceCard`, `EnvCard`, `svcStatus`, `DeployTimeline`, `ProjectTile`), and `Pods.tsx` a service's copies as circles (`PodsCell` with links, `PodDots` inside another link) |
| `src/components/cluster/groups.tsx` | Node groups: a node's group is its `group:<name>` tag (no group objects). `nodeGroup`, `useNodeGroups(nodes)` (groups in name order, ungrouped last, each with a colour from its place among the fleet's group names), `GroupChip`, `replicasOn`; used by the cluster tabs, the Clusters cards and the node page |
| `src/components/containers/ContainersTable.tsx` | The containers `DataTable` (state pills, Managed facet, logs, shell, restart, Adopt) shared by `/docker` and a cluster's **Containers** tab; `byNode` adds a Node facet |
| `src/components/ProjectDialogs.tsx` | Project drawers: edit, delete |
| `src/components/EnvironmentDialogs.tsx` | Environment dialogs: new (requires a project), rename, move or attach to a project, move to cluster, delete |
| `src/components/service-editor/` | The service editor used by **New service** (`/services/new`) and the **Configuration** tab: kind cards (**Container**, **Systemd**), one section component per card, the sticky section rail with its status marks (`StatusMark`, `sections.ts`) and the compose YAML mapping (`yaml.ts`) |
| `src/components/overview/`, `src/lib/overview.ts` | The cards of the **Overview** page. `overview.ts` has the rules without React: one state per service (`envServices`, `countStates`) and what needs attention (`attention`) |
| `src/components/service/` | The service page's **Overview** tab: `ServiceStatusStrip` (replicas, last deploy, endpoint, log ingest keys), `ServiceNodes` (one compact line per node with chips, **Logs** and a ⋯ / right-click menu, **Add node**) and `ServiceSummary` (definition and **On the node**, long values wrapped in full with copy buttons) |
| `src/components/PlacementDialog.tsx` | Replica or standby choice when a service is placed on a further node; checks Docker Engine for container services |
| `src/components/FormPage.tsx` | Full-page form layout: `FormPage`, `FormSection`, `ChoiceCards`, `FieldError`, `SummaryPanel`/`SummaryRow` and the `TILE` icon tones. Used by the ingress endpoint editor (`/ingress/endpoints/<id>`) |
| `src/components/ingress/` | `types.ts` (Site, SiteSpec, Balance labels), `sites.ts` (`useSites`, never throws; `sitesForApp`, `fanOut`), `EndpointEditor.tsx` (the full editor; each section is an `Editor*.tsx`), `endpointOptions.ts` (options left out at their default), `EndpointDialog.tsx` (the short form, shared by the Ingress page and **Expose through ingress** on a service, takes `initial`), `ServiceRoutes.tsx` (**Public routes** on a service's Network tab), `Routing.tsx` (replica / standby chips) |
| `src/components/feed/Feed.tsx`, `src/components/filters/`, `src/components/charts/StackedHistogram.tsx` | Shared feed pieces for **Logs**, **Audit log** and key/value detail grids: `Meta`/`MetaGrid` (`wrap` shows long values in full), `FeedTail`, `QueryInput`, `TimeRange`, `CheckDropdown`, `StackedHistogram` |
| `src/components/containers/` | The container page's tabs (`ContainerOverview`, `ContainerLogTab`, `ContainerEnvironment`, `ContainerLabels`). `ContainerLogTab` is shared with the node's Containers tab: stored lines, or live ones through `useLiveLines`, parsed by `logLines.ts`. `ContainerCharts` draws the resource history, `owner.ts` (maps a container to its Forge service or stack from its name or compose labels) and `OwnerLink` |
| `src/app/terminals.tsx`, `src/components/terminal/TerminalDock.tsx` | The bottom panel's tabs. A session has a `kind`: `node` (SSH), `container` (exec) or `logs`. A `logs` tab carries a `LogSpec` union (`source: "service"` today); a new log source adds a variant there and a case in `LogPane`. `openLogs(spec)` activates an open tab for the same source instead of adding one. Log tabs have no pop-out, login or terminal settings |
| `src/components/LogPane.tsx`, `src/api/logFollow.ts` | Log tab body and `useLogFollow`, the segment-by-segment follow loop (starts on mount, stops on unmount or pause, resumes from its cursor) |
| `src/components/Console.tsx` | Terminal panel for install and job output, and its feeds: `JobConsole`, `TokenConsole` |
| `src/components/JobsDrawer.tsx` | Jobs drawer and `JobDetail` (status band, step timeline, error with a hint, result card, console, raw payload and result), reused wherever a job is shown. The drawer groups jobs by time, folds runs of identical background checks into one row (`×12`), and hides healthy background checks unless **Show background checks** is on (`localStorage` `forge.jobs.background`); failed checks always show, in amber |
| `src/components/JobVisuals.tsx` | `KindIcon` (category icon in a tinted circle), `StatusIcon`, `JobStatusPill`, `jobTone` and tone classes, `ResultCard` (flat JSON results as key/value badges), `JsonView` (highlighted JSON) |
| `src/components/jobMeta.ts` | Human job titles and targets ("Install redis · lab-c", "Ingress status check · lab-c"), `jobAction` (title without target), `jobCategory`, `isBackground` (read-only checks, classified by operation), timings |
| `src/components/CancelJob.tsx` | Cancel button with confirmation for queued or running jobs |
| `src/components/JobLog.tsx` | `NodeJobTabs`: one tab per node for multi-node installs |
| `src/app/nav.ts` | Fleet navigation (`NAV_SECTIONS`): flat headed sections (an unlabelled first one, then Workloads, Infrastructure, Traffic, Observe, Admin). Items take an optional `cap` (a field of the console capabilities, or a list where any one is enough), `badge` (a `NavBadgeKey` from `api/navBadges.ts`) and `tag`. `visibleSections(caps)` drops items whose flag is not `true` and sections left empty. `UNLISTED_ITEMS` are routes reached from other pages (stacks, the App Store, installed packages, package updates, the old `/members`, `/access` and `/vault`, SFTP access, profile), listed so they keep their gate and header title. `gateOf(path)` finds the gate of a route; `flatItems` feeds the command palette. See [Navigation gating](#navigation-gating) |
| `src/api/access.ts` | `useMyCapabilities()` (`GET /api/v1/me/capabilities`, key `accessKeys.capabilities` under `["me"]`, `staleTime` 60 s) and the `ConsoleCapabilities` type |
| `src/app/RouteGate.tsx` | Wraps every page in the shell: a gated route the user may not open shows `NoAccess` (from `ui/`) instead of the page |
| `src/components/Sidebar.tsx`, `src/components/Header.tsx`, `src/app/Layout.tsx`, `src/app/crumbs.tsx` | The shell. `Sidebar` renders the brand, the pinned list and the sections with counters from `useNavBadges` (`src/api/navBadges.ts`, built on the existing queries and fetched only with the matching capability); on phones it slides in. `Header` holds the breadcrumbs, the palette button, **New service**, jobs, alerts and the account menu (profile, theme, sign out). `Layout` adds the status bar, the terminal dock and the phone bottom nav. Pages publish their breadcrumb trail with `useCrumbs([{ label, to }, …])`; a page that shows a record by id publishes its name. Without one, `routeCrumbs` (`src/app/routeCrumbs.ts`) shows the nav label and a readable next segment (`new` → **New stack**, `new-container` → **New container**, `add` → **Add node**, an id → its first 8 characters). State chips (`Status`, `StatusBadge`, the stack `StateChip`) show `stateLabel` from `src/lib/format.ts`, so `awaiting_approval` reads **awaiting approval** |
| `src/styles/forge.css`, `src/components/ui/forge.tsx`, `src/components/ui/datatable.tsx` | The redesign layer: mockup class names (`card`, `phead`, `badge`, `btn pri`, `kpi`, `tabs`, …) as a Tailwind components layer; `PageHead`, `Card`, `Kpi`, `StatusBadge`, `Pill`, `Hint`, `Pop`, `InfoTip`, `TabBar`, `FEmpty`; and `DataTable` (search with <kbd>/</kbd>, status pills, facets as tokens, the **View** menu, sort, 10/25/50 pages, nested groups, phone cards; the view is kept in `localStorage` under `forge.table.<storageKey>`). `Drawer` in `ui/dialogs.tsx` is resizable (380 px up to the window, remembered in `forge.drawer.w`) |
| `src/components/Pins.tsx` | Pinned items: the **Pinned** sidebar section and `PinToggle` for detail headers (service, node, cluster). Hooks and types in `src/api/pins.ts` (`GET/PUT/DELETE /api/v1/me/pins`, optimistic through `useAction`); a missing endpoint hides everything |
| `src/components/CommandPalette.tsx` | <kbd>Ctrl</kbd>+<kbd>K</kbd>: recent choices, pages, actions, pins, and nodes, services, projects and clusters from the cached list queries (services and local names load only while it is open) |
| `src/components/OnboardingDrawer.tsx` | Console and error of a node that is being onboarded |
| `src/pages/Settings.tsx`, `src/pages/ServerSettings.tsx`, `src/components/SettingsTabs.tsx` | **Profile** (`pages/Settings.tsx`): sections are `/profile/$section`; `/profile`, `/settings/$section` and the old `#connected-apps` / `#remote-access` anchors redirect (the latter to **Tunnels**). `/settings` itself is the server-level page `pages/ServerSettings.tsx` (hooks in `src/api/server.ts`); `SettingsTabs` links it with **Analytics**, **Updates** and **Plugins** |
| `src/pages/Team.tsx`, `src/pages/Secrets.tsx` | `/team?tab=members\|access\|roles\|accounts` (the old `/members` and `/access` redirect) and `/secrets?tab=vault\|nodes\|registries` (the old `/vault` and `/settings/registries` redirect) |
| `src/components/tunnels/` | Port tunnels (D-100): `parts.tsx` (`TunnelTable`, target links, `tunnelCommand`), `CreateGrant.tsx`, `ServicePorts.tsx` (the read-only **Ports** block on service, stack and package pages), `MyTunnels.tsx` (Settings → Tunnels). `pages/Tunnels.tsx` is **Admin → Tunnels & SFTP**. Hooks `useTunnels`, `useTunnelHistory`, `useTunnelGrants`, `useServicePorts` never throw; an older server without the endpoints yields `supported: false` |
| `src/components/UpdateBadge.tsx` | Header pill when a newer Forge release is out; links to `/admin/updates` (`pages/ForgeUpdates.tsx`). Both use `useForgeUpdate`, `useForgeReleases` and `useApplyForgeUpdate` from `api/hooks.ts` |
| `src/components/versions/` | The version picker (D-323): `VersionPicker` with a wrapper for packages and one for images, and the install wizard's version step. Data in `api/packageVersions.ts` |
| `src/components/updates/` | Package updates: the dashboard card, the badge, the update dialog and the row menu (skip, remind, go back). Data in `api/packageUpdates.ts` |
| `src/components/NotificationBell.tsx` | The bell: firing alerts, and package updates this browser has not shown yet (kept in `localStorage`) |
| `src/pages/` | One file per route, lazy-loaded |

`src/app/Layout.tsx` renders the terminal pop-out windows (`/popout/…`) and
the MCP consent page (`/connect`) without the console shell.

## Navigation gating

The console hides what the server would refuse. The server stays the
authority: every endpoint authorizes its own requests, and the console only
avoids showing entries and pages that would fail.

1. `GET /api/v1/me/capabilities` returns one boolean per gated area, computed
   with the Cedar authorizer (see the
   [REST reference](/docs/reference/rest-api/#console-capabilities) for each flag's
   action).
2. An item in `NAV` names the flag it needs with `cap`. `Sidebar` and the
   command palette show it only when the flag is `true`; a section with no
   items left is hidden. While the capabilities load, only items without a
   `cap` show, so forbidden entries never flash.
3. `RouteGate` in the layout checks the route of the current page with
   `gateOf(path)`: the gated item whose `to` is the path or a parent of it.
   Detail routes inherit their list's gate (`/nodes/<id>` uses **Nodes**).
   Without the flag it renders `NoAccess`.
4. The query key sits under `["me"]`: signing in, stepping up and granting or
   revoking a role binding invalidate `["me"]` and refresh the flags.

To gate a new page, add a field to `ConsoleCapabilities` in
`src/forge/crates/services/forge-identity/src/console_access.rs` and `src/api/access.ts`, map it
to the action the page's main endpoint authorizes, set `cap` on its `NAV`
item, extend the test in `tests/it/console_access.rs` and document the field.

## Conventions

- The session never touches JavaScript: no tokens in `localStorage`.
- Server state lives in TanStack Query; WebSocket events invalidate queries.
- Hooks return complete, normalized objects. An older server without the
  endpoint, or a failed request, gives empty defaults rather than a crash
  (see `useTraffic` in `src/api/traffic.ts`, `useOnboardingNodes`,
  `useOnboardingConsole`, `useForgeUpdate`).
- Unsupported actions explain why (`title`) instead of disappearing.
- Light and dark themes come from the tokens in `styles.css`; never use
  hard-coded colours. Terminal and console panels use the `term-*` tokens
  (`bg-term`, `text-term-fg`, `text-term-prompt`, `text-term-bad`), which
  stay dark in both themes.
- Access colours: the `grant-*` tokens (`grant`, `grant-add`,
  `grant-remove`, `grant-narrow`, each with a `-soft` background, and
  `grant-line`) colour access tags, and the `level-*` tokens give each
  resource level (workspace, project, environment, service, cluster,
  node) its own chip colour. Use `Tag` (states: held, add, remove,
  inherited, narrow, builtin for a read-only built-in role binding),
  `TagLegend` and `LevelChip` from `components/access/` rather than styling
  tags by hand. The Access dashboard shows role bindings next to access
  profile assignments through `builtinAt` (`components/access/builtin.ts`).
- Command and job output goes through `Console`: `$ ` lines are prompts,
  `error:`, `forge-install: error:` and `installer failed (exit N)` lines
  are errors. It follows the end until the user scrolls up and has a copy-all
  button.
- Name jobs with `jobTitle` and link their target with `TargetLink`, rather
  than showing raw kinds and ids.
- Show who created or ran something with `<PrincipalName value={…} />`
  (`usePrincipals()` from `src/api/principals.ts` in a column or search), never a
  raw `user:<id>`. It names users and service accounts, Forge's own tasks
  (`system:tag-watch` is "tag watch"), and falls back to the short id. It
  fetches `/users` only with `users_manage` and `/service-accounts` only with
  `access_manage` (`principalLists`), so no viewer ever causes a refused (and
  audited) request; everyone else sees their own name and short ids. Normalize
  wire principals (`{ type, id }` or a string) with `principalRef`.
- Keyboard-first, ARIA labels on controls, Radix for dialogs and menus.
- Dropdowns are `Select` (`SearchSelect`), never a plain `<select>`.
- A table row with a `RowMenu` also opens the same actions on right-click:
  build the `RowAction[]` once, pass it to `RowMenu` and spread
  `useRowMenu().rowProps(actions, label)` on the `<tr>`, then render its
  `menu` once. The browser menu stays on links, form fields and selected text.
- Disabled actions say why: `title` on buttons, `hint` on `RowAction`.
- Large create forms are pages, not modals (`/stacks/new`,
  `/stacks/new-container`, `/services/new`, `/ingress/endpoints/<id>`): a `PageCrumb` back
  link, `PageHeader`, the form, and an `ActionBar` with Cancel and the submit
  button. Preselect through search parameters (`?node=`, `?environment=`).
  Keep `Modal` for short forms (under about 8 fields) and confirmations.
- New sectioned forms use `components/FormPage.tsx`: `FormPage` (crumb,
  header, sticky section nav with an ok/error state per section, optional
  live `SummaryPanel`, `ActionBar`; one column at 720px and below),
  `FormSection` (tinted icon tile from `TILE`, title, one plain sentence),
  `ChoiceCards` for key either/or choices instead of a bare select, and
  `FieldError` for the message beside a field. Rare options go under an
  **Advanced** `<details>`. After submit, the page shows the job
  (`InstallJobs`/`JobDetail`) instead of closing.
- The sidebar is always the fleet navigation. A per-cluster view is a filter
  (`/nodes?cluster=<id>`, `/services?cluster=<id>`, `/ingress?cluster=<id>`)
  or a tab of the cluster page (`/clusters/<id>?tab=overview|network|containers`),
  never a separate route.
- List pages put their filters in a `FilterBar` (`components/filters/`): an
  optional status `Segmented` control with counts, a fixed-width search,
  pill dropdowns (`FilterDef`, single or multi select), **Clear filters** and
  the `ViewToggle` on the right. Every filter is typed URL search declared in
  `validateSearch` (helpers in `lib/search.ts`), so a filtered view is a link.
- Event feeds (**Logs**, **Audit log**) share their parts: a search, the time
  range (`TimeRange`: presets, **All** and a **Custom** popover) and the other
  filters. **Logs** puts the search last, because it works inside the rest.
  Below sits a `StackedHistogram`
  (`components/charts/`) under a header with the total, which hides it
  (remembered in `localStorage`); on **Logs** the levels in that header are
  the legend and the filter. Then follows a `<ul>` of one-line rows. Each row is a
  `<button aria-expanded>` with a compact `stamp()` time (full `time()` in the
  tooltip), and it expands to a `MetaGrid` of `Meta` key/value lines
  (`components/feed/Feed.tsx`). `FeedTail` loads older pages when it scrolls
  into view.
- Layout modes: declare the page's options (`VIEW_LIST`, `VIEW_CARDS`,
  `groupedView("cluster", "By cluster", Icon)`), read the mode with
  `usePageView(key, options, search.view, setUrl)` (`?view=` wins, then the
  remembered choice) and render the grouped mode with `GroupedSections`,
  which reuses the page's table rows inside collapsible sections.
- `PageHeader` is one compact row: eyebrow, title, a one-line description
  (full text in the tooltip) and the actions. A tab panel that needs its own
  note and actions uses `SectionBar`, not a second header.
- Edit forms show `UnsavedBar` only while the draft differs from the server
  value: Discard, Save (with spinner) and an optional extra action (the
  service editor's **Save and deploy**). It sticks to the bottom of the
  content area and asks with `Confirm` before leaving the page while dirty.
  Success is a toast; there is no always-visible save strip.
- Motion uses the `--motion-fast`, `--motion-base` and `--ease-out` tokens:
  pages fade and rise 4 px on route change, `FadeSwitch` (and Radix tab
  panels) fade on tab and view switches, controls with the `press` class
  scale to 0.97 when pressed, and dialogs and drawers fade by `data-state`.
  Everything is off under `prefers-reduced-motion` (spinners keep turning).
- Lists show `Skeleton` while loading, `ErrorNote` on failure and `Empty`
  with a next step when there is nothing (`QueryState` wraps the first two);
  mutations toast success and `errorText(e)` on failure.
- Dense text uses the size tokens `text-2xs` (11 px: labels, ids, numbers)
  and `text-sm-dense` (13 px: table and list text), not `text-[11px]` or
  `text-[13px]`.
- On solid `accent`, `ok` or `bad` fills use `text-bg`, not `text-white`: those
  colours are light in the dark theme.
- Budget: under 200 KB of gzipped initial JavaScript (about 185 KB today);
  `npm run build` prints the chunk sizes.
