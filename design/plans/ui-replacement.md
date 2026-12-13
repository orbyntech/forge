# Console UI replacement (mockups → src/console)

The console moves to the redesign in `design/plans/mockups`. Each mockup page
`x.html` has a spec `x.md`; the shared pieces are in `_components.md`.

## Foundation (done first)

- `src/console/src/styles/forge.css`: the mockup stylesheet as a Tailwind
  components layer, with its variables mapped onto the console tokens. Pages use
  the mockup class names (`card`, `phead`, `badge b-ok`, `btn pri`, `grid g3`,
  `kpi`, `tabs`, `hint`, `field`, `input` …). Utilities still override them.
- Shell: `components/Sidebar.tsx` (flat headed nav from `app/nav.ts`),
  `components/Header.tsx` (breadcrumbs, Ctrl+K, jobs, alerts, account menu),
  `app/Layout.tsx` (`.app` grid, phone bottom nav). Pages publish their trail
  with `useCrumbs([{ label, to }, …])` from `app/crumbs.tsx`.
- `components/ui/forge.tsx`: `PageHead`, `Card`, `Kpi`, `StatusBadge`,
  `toneOf`, `Pill`, `Hint`, `Pop`, `InfoTip`, `TabBar`, `FEmpty`.
- `components/ui/datatable.tsx`: `DataTable` (search with `/`, status pills,
  facets, tokens, View menu, sort, 10/25/50 pages, nested groups, phone cards).
- `Drawer` (`components/ui/dialogs.tsx`): resizable 380–820 px, remembered,
  with `sub` and `footer` props. `Select` is already the searchable dropdown.

## Routes

| Mockup | Route | Page file |
| --- | --- | --- |
| index | `/` | `Overview.tsx` |
| apps / app | `/apps`, `/apps/$appId` | `Apps.tsx`, `AppDetail.tsx` |
| projects / new-project | `/projects`, `/projects/new` | `Projects.tsx`, `NewProject.tsx` |
| project / environment | `/projects/$projectId`, `/projects/$projectId/env/$envId` | `Project.tsx`, `Environment.tsx` |
| services / service / new-service | `/services`, `/services/$serviceId`, `/services/new` | existing files |
| templates | `/templates` (catalog detail stays `/app-store/$packageId`) | `Templates.tsx` |
| clusters / new-cluster / cluster | `/clusters`, `/clusters/new`, `/clusters/$clusterId` | `Clusters.tsx`, `NewCluster.tsx`, `ClusterDetail.tsx` |
| nodes / node | `/nodes`, `/nodes/$nodeId` | existing files |
| networks / docker | `/networks`, `/docker` | `Networks.tsx`, `Docker.tsx` |
| ingress | `/ingress` (DNS stays at `/dns`) | `Ingress.tsx` |
| logs / alerts / jobs / audit | as today | existing files |
| team | `/team` (old `/members`, `/access` stay reachable) | `Team.tsx` |
| secrets | `/secrets` (old `/vault`, `/settings/registries` stay) | `Secrets.tsx` |
| settings / profile | `/settings`, `/profile/$section` | existing files |
| login | outside the shell | `Login.tsx` |

## Not built now (large gaps: they wait for a decision, CLAUDE.md rule 7)

Node groups (placement stays tag-based), the SSO app gateway (`access`,
`launch`, the service "Open ▾" SSO menu, DB Studio; see `app-sso-gateway.md`),
Caddy/Traefik controllers and the external-LB mode, host networks with
per-network probing and the network map, migrating native clusters to Swarm
with workloads in place, `forge.yml` and full-stack templates, project and
environment variables, preview environments, Git builds, autoscale, log-query
alert rules, backups, firewall management, user cron, the SQL console, and
switching the logging engine at runtime. The UI leaves these out instead of
showing controls that do nothing.

## API additions (contracts the UI codes against)

All new endpoints authorize in the handler, audit every mutation (denials
included), clamp list limits, and take cursors as opaque `before` values.
Hooks in `src/console/src/api/` normalize every field, so an older server
without the endpoint still renders.

### Jobs

- `GET /api/v1/jobs?status=&kind=&resource=&principal=&since=&before=&limit=`:
  `limit` clamped to 1..500 (default 100); `before` is the `created_at` (ms) of
  the last row of the previous page. Response stays a JSON array of jobs.
- `POST /api/v1/jobs/{id}/retry`: re-submits a finished failed or cancelled job
  with the same kind and input. Returns the new job `{ id, … }`. Action
  `job.retry`, authorized like submitting that kind; audited.

### Deployments feed

- `GET /api/v1/deployments?project=&environment=&service=&since=&before=&limit=`:
  newest first, `limit` 1..200 (default 50). Each row:
  `{ id, service_id, service_name, environment_id, project_id, status, release, principal, created_at, finished_at }`.
- `GET /api/v1/deployments/stats?since=&bucket=hour|day&project=&environment=`:
  `{ buckets: [{ t, total, failed, rolled_back }] }`, at most 200 buckets.

### Alerts

- `GET /api/v1/alarms` also takes `since`, `until` and `before` (cursor).
- `GET /api/v1/alarms/stats?since=`: `{ per_day: [{ t, fired, resolved }], per_rule: [{ rule_id, rule_name, fired }], mttr_ms, deliveries: { sent, failed, pending } }`.
- `POST /api/v1/notification-deliveries/{id}/retry`: re-queues a failed delivery. Audited.

### Audit

- Audit entries gain `source_ip` (nullable; recorded for HTTP requests from the
  connection address, or the trusted proxy header when configured).
- `GET /api/v1/audit/export?format=csv|ndjson&<same filters as /audit/page>`:
  streamed, capped at 100 000 rows, requires `audit_view`. Audited as
  `audit.export`.

### Environments

- `PATCH /api/v1/environments/{id}` `{ name?, protected?, auto_deploy? }`.
  Turning `protected` off needs MFA step-up. Audited.
- `POST /api/v1/environments/{id}/promote` `{ from: <env id>, dry_run: bool }`:
  diffs the source environment's services file against the target and, unless
  `dry_run`, applies it as a services-file job. Returns
  `{ plan: <services plan>, job_id? }`.
- `POST /api/v1/environments/{id}/redeploy`: redeploys every service; returns `{ job_ids: [] }`.

### Clusters and projects

- `GET /api/v1/clusters` rows gain `environment_count`, `service_count`,
  `region` (nullable, settable by `PATCH /api/v1/clusters/{id}` `{ region }`).
- Projects gain `owner` (free text, nullable) and `color` (one of a fixed
  palette name, nullable), settable on create and update.

### Registries

- `POST /api/v1/registries/{id}/test`: logs in to the registry from the server
  (no secret leaves the server) and returns `{ ok, status, message, checked_at }`;
  stores `last_status` and `last_checked` on the registry, which the list now
  returns. Audited.

### Users and sessions

- `GET /api/v1/users` rows gain `last_active` (ms, nullable) and `disabled` (bool).
- `PATCH /api/v1/users/{id}` `{ disabled?: bool, display_name? }` and
  `DELETE /api/v1/users/{id}`: `users_manage`, step-up for delete, never for
  yourself, never the last platform admin. A disabled user's sessions and API
  keys stop working at once.
- `GET /api/v1/me/sessions`: your browser sessions `{ id, created_at, last_seen, user_agent, ip, current }`;
  `DELETE /api/v1/me/sessions/{id}` signs one out. Ids are not session tokens.

### Fleet views

- `GET /api/v1/docker/containers?cluster=&node=`: fans out to the nodes on the
  server with bounded concurrency and a per-node timeout; returns
  `{ nodes: [{ node_id, node_name, ok, error?, containers: [...] }] }`.
- `GET /api/v1/connectivity?cluster=`: the latest per-node probe results combined:
  `{ links: [{ from, to, ok, latency_ms, checked_at }] }`.
- `GET /api/v1/metrics/history?cluster=&from=&to=&bucket=`: fleet or cluster
  CPU and memory averages `{ points: [{ t, cpu_pct, mem_pct }] }`, at most 500 points.

### CLI

Every new endpoint gets a `forge` command: `jobs list --kind --resource --since`,
`jobs retry`, `deployments list/stats`, `alerts stats`, `alerts deliveries retry`,
`audit export`, `environments update --protected --auto-deploy`,
`environments promote --from [--dry-run]`, `environments redeploy`,
`clusters update --region`, `projects create/update --owner --color`,
`registries test`, `users disable/enable/delete`, `auth sessions list/revoke`,
`docker ps --cluster`, `nodes connectivity --cluster`, `metrics history`.
