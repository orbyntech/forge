# Single sign-on into app web UIs and database clients

**Status:** proposed, needs a decision (draft D-285 at the end) · **Date:** 2026-12-13 ·
**Mockups:** [access.html](mockups/access.html), [launch.html](mockups/launch.html),
[apps.html](mockups/apps.html), [service.html](mockups/service.html) (Open menu and
"Web UI & access" tab)

## Summary

Many catalog apps have a web UI of their own: Grafana, pgAdmin, phpMyAdmin,
ClickHouse Play. Today each one needs its own login, and every admin password
sits wherever the install left it.

This plan adds an **access gateway** to the Forge server. In the console, a user
clicks **Open**. A new tab opens on the gateway, already signed in to the app,
under a path such as `https://apps.forge.example.com/pgadmin/`. The gateway
signs the user in with their Forge identity, or injects a credential it unseals
from the vault. That credential never reaches the browser.

SQL Server and several other engines have no usable web UI of their own. For
them, Forge installs **DB Studio** beside the Forge server: CloudBeaver
Community, an Apache-2.0 web client for most SQL engines. DB Studio sits behind
the same gateway.

**Feasibility.** Every piece exists off the shelf or is small to build:

- Grafana, pgAdmin and CloudBeaver accept a trusted identity header from a
  reverse proxy.
- phpMyAdmin has a documented sign-on mode.
- ClickHouse Play takes HTTP basic credentials that the gateway can add.

The real work is in Forge: the gateway, launch tickets, credential tiers and
rotation, and the security boundary.

## Goals

- **One click, signed in.** Opening any managed app UI from Forge needs no
  second login.
- **No passwords in the browser.** Admin and database passwords live in the
  vault and are injected server-side. Nobody types them, and nobody sees them
  unless they reveal the vault item, which is audited.
- **Access follows Forge roles.** A Viewer gets read-only, an Operator gets
  read/write, and an Owner can step up to superuser with MFA and a reason.
- **One generic database client** for engines without a good web UI, starting
  with SQL Server.
- **Installed natively beside the Forge server.** Each tool runs as its own
  system user, listens on 127.0.0.1 only, and is updated with Forge.

## Non-goals (this plan)

- **Forge as an OIDC identity provider for third-party apps.** This is phase 3.
  Header and hand-off sign-in cover phases 1 and 2.
- **Exposing app UIs on the public internet.** The gateway is reached the same
  way as the console.
- **Browser-side database drivers, or a Forge-written SQL IDE.** The built-in
  "Databases" tool in the mockups becomes a link to DB Studio.
- **Managing users inside apps that keep their own accounts.** Wiki.js and the
  RustFS console are listed as "App's own login".

## What exists today

All of this comes from a survey of the repository on 2026-12-13.

- **Console session.** `forge_session` is HttpOnly, `Path=/` and
  `SameSite=Strict`, set in `forge-server/src/auth.rs`.
- **OIDC.** Forge is an OIDC client only (`forge-identity/src/oidc.rs`). Its
  OAuth server serves MCP connectors and the CLI; it issues no ID tokens to
  apps.
- **Vault.** Envelope-encrypted items are linked to nodes, services and
  clusters (D-031). `api/vault/item_use.rs` (`authorize_item_use`,
  `open_item_in`) already lets features unseal an item server-side. Health-check
  headers, Swarm secrets, service secret files and node bootstrap all use it.
- **Install passwords.** App Store packages write the generated admin password
  to a file on the node. It is not put in the vault, and `Package` has no typed
  credentials field.
- **"Open console".** `forge-catalog/src/console_link.rs` and
  `forge-server/src/service_console.rs` build a direct link to an ingress
  hostname or `node:port`. The code says Forge "neither proxies the page nor
  signs anyone in".
- **Proxying.** The Forge server has no HTTP reverse proxy to apps. Port tunnels
  (D-091, D-100, D-122) relay TCP from a node through the control plane, with
  grants, lifetimes and a 15 s recheck. This is the path the gateway reuses to
  reach databases on nodes.
- **Scope rule.** `design/plans/service-orchestration.md` lists "proxying a
  product console through Forge, or single sign-on into it" as out of scope.
  **This plan amends that.**
- **Original intent.** `design/plans/inital_plan.md` §8 already describes an
  access gateway with single-use tickets and vault credential injection, with
  Adminer, pgAdmin, phpMyAdmin and CloudBeaver behind it. This plan makes that
  concrete.

## Feasibility per app

"Verified" means the mechanism is in the vendor's current documentation (see
Sources). "Spike" means it is likely, but needs a hands-on check before
building.

| App | Own web UI | How the gateway signs in | Runs under a path | Verdict |
| --- | --- | --- | --- | --- |
| Grafana | Yes | Trusted header: `[auth.proxy]` with `header_name = X-WEBAUTH-USER`, `whitelist` set to the gateway, users auto-created, role from a header | Yes: `root_url` plus `serve_from_sub_path` | Verified |
| Loki | No | Opens Grafana Explore on a Loki data source that Forge provisions | via Grafana | Verified |
| pgAdmin 4 | Yes | Trusted header: `AUTHENTICATION_SOURCES = ['webserver']`, `WEBSERVER_REMOTE_USER = 'X-Forwarded-User'`, `WEBSERVER_AUTO_CREATE_USER = True`; server list and passfile written by Forge | Yes: `X-Script-Name` / `SCRIPT_NAME` | Verified (auth); spike (path behind our proxy) |
| phpMyAdmin | Yes | Session hand-off: `auth_type = 'signon'` with `SignonSession` and `SignonScript`; a Forge script fills the session server-side | Yes: `PmaAbsoluteUri` | Verified |
| MySQL, MariaDB | No | phpMyAdmin, or DB Studio | — | Verified |
| **SQL Server** | **No** (SSMS is a desktop app) | **DB Studio** (CloudBeaver) by trusted header; Adminer as the light option | Yes | Spike (CloudBeaver details below) |
| ClickHouse | Play page (`/play`) | Injected credential: the gateway adds `Authorization: Basic` for the user's tier | Spike: Play calls the server root; may need a path rewrite | Spike; DB Studio covers it anyway |
| Redis, Valkey | No | Redis Commander (MIT): no login of its own, so it binds to 127.0.0.1 and the gateway is the only way in | Yes (`URL_PREFIX`) | Spike |
| RedisInsight | Yes | Not offered: SSPL, not an OSI licence | — | Rejected |
| Prometheus | Yes, no auth | Gateway only | Yes (`--web.external-url`) | Verified |
| RustFS console, Wiki.js | Yes, own accounts | Not managed. Opens behind the gateway; the admin password is in the vault | Usually | Phase 3 (OIDC) |

## The generic database client

Requirements:

- An open-source licence we can install and run.
- SQL Server, PostgreSQL, MySQL/MariaDB and ClickHouse support.
- A way to trust our gateway's identity.
- A native install beside the Forge server.
- Active maintenance.

| | CloudBeaver Community | Adminer 5 | LibreDB Studio | WhoDB |
| --- | --- | --- | --- | --- |
| Licence | Apache-2.0 | Apache-2.0 or GPL-2.0 | MIT (one EPL-2.0 dependency) | Apache-2.0 |
| SQL Server | Yes (current docs list it in Community; older guides put it in Enterprise) | Yes | Yes (tedious driver) | **No** |
| Other engines | PostgreSQL, MySQL, MariaDB, ClickHouse, Oracle, SQLite, DuckDB, Db2, Trino… | MySQL, PostgreSQL, SQLite, Oracle | 18 drivers incl. Redis, MongoDB, ClickHouse | PostgreSQL, MySQL, SQLite, MongoDB, Redis, ClickHouse, Elasticsearch |
| Sign-in hook | Reverse-proxy header authentication (documented for Community) | Login plugin (we write a small one) | OIDC (needs Forge as an IdP) | — |
| Runtime | Java (bundled runtime); about 0.5–1 GB RAM | PHP plus Microsoft `sqlsrv` drivers for SQL Server | Node.js | Go, single binary |
| Maturity | DBeaver team, years of releases | Long-lived; 5.x active in 2025 | Young (about 1.4k stars) | Active |

**Recommendation: CloudBeaver Community as DB Studio.**

- It covers every SQL engine in the catalog, including SQL Server.
- It is Apache-2.0 and actively developed.
- It accepts a trusted header from a reverse proxy, which is exactly our model.

The cost is memory, so DB Studio is a companion tool the operator installs, not
something always on.

**Adminer 5 is the documented light alternative** for small servers. It is one
PHP file, and we would ship a small login plugin that trusts the gateway's
signed header. The catch is that SQL Server under Adminer needs Microsoft's PHP
drivers on the Forge host.

**Revisit LibreDB Studio** in phase 3, once Forge can act as an OIDC provider.
It would also cover Redis and MongoDB in one tool.

**Spike before building** (one or two days):

1. Install CloudBeaver Community natively. Confirm reverse-proxy header login,
   role mapping from a header, and SQL Server, PostgreSQL and ClickHouse
   connections in the current release.
2. Confirm we can create or update connections, with credentials for the
   user's tier, through its configuration files or GraphQL API, and that saved
   credentials stay encrypted at rest.
3. Read the line in the v26.3 docs that says an Enterprise licence is needed
   "to deploy a custom server instance", and confirm it does not apply to a
   standard install behind a reverse proxy.
4. Confirm it runs under a path (`rootURI`) behind our proxy, including its
   WebSocket.

## Architecture

### Components

- **Access gateway.** A second HTTP listener in the `forge-server` process,
  bound to the gateway origin. It parses requests, authenticates the app
  session cookie, then streams to the upstream app (HTTP/1.1 and WebSocket).
  Like the API handlers, it contains no business rules.
- **`forge-app-access` service crate** (new, in `crates/services/`, shaped
  like `forge-files`). It owns:
  - launch tickets;
  - app sessions;
  - resolving which tier and app role a user gets;
  - the sign-in adapters;
  - registering web UIs and database connections;
  - the credential rotation job (a `JobHandler`).

  Its ports:
  - `AppAccessStore` for tickets, sessions, web UIs and connections;
  - `VaultItems` for unsealing and rotating items, through the existing
    `item_use` path;
  - `UpstreamDialer` for 127.0.0.1, or a node through the tunnel relay;
  - `Clock`.

  `forge-store` implements the store. `state.rs` wires it all.
- **Companion tools.** DB Studio, pgAdmin, phpMyAdmin and Redis Commander.
  Each is a catalog package with a new placement, "beside the Forge server". It
  is installed natively, under its own system user (`forge-cloudbeaver`,
  `forge-pgadmin`, …), listens on 127.0.0.1, and is updated from the release
  feed.
- **Catalog changes.**
  - `Package` gains a typed `credentials` field (admin user, how to create
    tier users, how to rotate) and a typed `web_ui` field (adapter, path
    support, settings). These replace credentials described in free text in
    `notes`.
  - `ConsoleLink` stays for apps that are not managed.

### Where the gateway lives: a separate origin, not a console path

If app UIs were served under a path on the console's own origin
(`https://forge.example.com/apps/grafana/`), any script running inside Grafana,
pgAdmin or phpMyAdmin would be same-origin with the console. It could call the
Forge API with the user's `forge_session` cookie. A cross-site-scripting bug in
any proxied app would then become a Forge account takeover.

So apps get a path on a **different origin**. Three modes are offered in
Gateway settings:

1. **Path on a separate origin** (default): `https://apps.forge.example.com/<app>/`.
   It needs one more hostname and one certificate.
2. **Path on a separate port**: `https://forge.example.com:8443/<app>/`, for
   installs without a spare hostname. A different port is a different origin.
3. **Subdomain per app**: `https://<app>.apps.forge.example.com/`. This
   isolates apps from each other too, but needs wildcard DNS and a wildcard
   certificate. Phase 3, and for apps that cannot run under a path.

In modes 1 and 2, apps share an origin with each other, though never with the
console. Each app's session cookie is path-scoped, but a path is not a
security boundary against script. That is acceptable for admin tools that only
operators reach. Mode 3 is the answer where it is not.

### Launch flow

1. In the console, the user clicks **Open** (the service page, Applications or
   App access).
2. The console calls `POST /api/v1/app-access/launch` with
   `{target, tier, reason?}`. The handler:
   - authorizes (`app_ui.open` or `app_db.connect`);
   - checks step-up when the tier is superuser;
   - audits;
   - asks the service for a ticket: 32 random bytes, 30 s lifetime, single
     use, stored only as a hash and bound to the console session and the
     target.
3. The console submits a hidden form with the ticket, by **POST** with
   `target=_blank`, to `https://apps.forge.example.com/_forge/launch`. The
   ticket is never in a URL, so it never reaches logs or history.
4. The gateway exchanges the ticket for an **app session** and sets the cookie
   `forge_app` (HttpOnly, Secure, SameSite=Lax, path-scoped to the app). It
   then redirects to `/<app>/`.
5. On every request to `/<app>/`, the gateway:
   - finds the app session (`forge_app` cookie) and checks idle and absolute
     expiry;
   - every 15 s, rechecks the user's authorization, as tunnels do;
   - strips every identity header the browser sent (`X-Forge-*`,
     `X-WEBAUTH-USER`, `X-Forwarded-User`, `Authorization` when the adapter
     injects it);
   - applies the app's sign-in adapter and proxies to the upstream.
6. The session ends on idle timeout (30 min), at the longest lifetime (8 h, or
   1 h on the superuser tier), on Forge sign-out, on a role change, or when an
   admin ends it. Every request after that redirects to a "signed out" page.

### Sign-in adapters

| Adapter | What the gateway does | Used by |
| --- | --- | --- |
| Trusted header | Sets `X-Forge-User`, `X-Forge-Email`, `X-Forge-Role` and the app's own header name. The app trusts them only from 127.0.0.1 (Grafana `whitelist`; the tools bind to localhost). | Grafana, pgAdmin, DB Studio |
| Session hand-off | Calls the app's sign-on script with a short-lived HMAC-signed assertion. The script, shipped by Forge and run as the tool's user, reads the tier's password from a 0600 file that Forge provisions from the vault, and opens the app session. | phpMyAdmin, Adminer |
| Injected credential | Adds `Authorization: Basic …` for the tier's database user on each upstream request. | ClickHouse Play |
| Gateway only | Nothing to add. The tool has no login, listens on 127.0.0.1, and only the gateway can reach it. | Redis Commander, Prometheus |
| App's own login | Proxies only. The user signs in with an account in the app. | Wiki.js, RustFS console |

### Reaching databases on nodes

A companion tool connects to a database on a node at its address on the
cluster network, when the Forge server is on that network. Otherwise it goes
through the port-tunnel relay (D-091), dialled by the server, not the browser.
The database port is never published for this.

## Credentials and tiers

- **At install.**
  - A catalog database install stores its admin password as a vault item linked
    to the service, `<project>-<env>-<service> · <admin user>`, instead of only
    a file on the node. The existing node-side file stays for the app's own
    use.
  - Installs that already exist are adopted by a one-off job that reads the
    node file through the agent and seals it.
- **Tiers.** Up to three database users per connection.
  - `forge_ro`: read-only grants and a statement timeout.
  - `forge_rw`: read and write on the application schemas, no DDL on system
    objects.
  - **Superuser**: the admin account.

  Each tier password is its own vault item. A job creates the tier users with
  engine-specific SQL. Its steps are idempotent: create the role if missing,
  then set the password.
- **Who gets what.** This is set per connection from the user's Forge role on
  the environment. The default: Viewer and Deployer get read-only, Developer
  and Operator get read/write, Owner gets superuser.
  - Superuser always asks for MFA, even after a recent MFA sign-in.
  - On protected environments it also asks for a reason, is limited to 1 hour
    and is flagged in the audit log.
- **Rotation.** A `JobHandler` sets a new password on the database, writes it
  to the vault, updates the tool's stored connection, then ends sessions on
  that tier. It runs every 30 days by default, or manually from the drawer.
  Each step is safe to repeat.
- **Never in the browser.** Credentials are not put in tickets, cookies or
  URLs, and are not sent to the client. Request logs record paths only.
  Unsealing goes through `authorize_item_use`, so every use is audited.

## Authorization and audit

- **New Cedar actions** (in `forge_core::Action` *and* the schema):
  - `app_ui.open` on a web UI, with context `app_role`;
  - `app_db.connect` on a database connection, with context `tier` and
    `reason`;
  - `app_access.manage` for registering UIs and connections and changing
    gateway settings;
  - `app_access.session.end`.
- **Checks happen** in the launch handler, again when the ticket is exchanged,
  and on the 15 s recheck. Never in the UI alone.
- **Audit events:**
  - `app_access.open`: who, what, tier or role, reason, IP;
  - `app_access.denied`;
  - `app_access.session_ended` with its cause;
  - `app_access.credential_rotated`;
  - optionally, statements DB Studio ran on the superuser tier, read from its
    query log.

## Data model (sketch)

All in a new migration, using `TEXT` and `BIGINT` only, with epoch-ms
timestamps and 0/1 flags.

- **`app_web_ui`:** `id`, `service_id`, `preset`, `adapter`, `path`,
  `open_policy`, `role_map` (a typed struct, serialised), `enabled`.
- **`app_db_connection`:** `id`, `service_id`, `engine`, `clients`, and the
  vault item ids for each tier, plus `tier_map`, `rotate_days` and
  `rotated_at`.
- **`app_session`:**
  - identity: `id_hash`, `user_id`, `console_session_id`;
  - target: `target_kind`, `target_id`, `tier_or_role`;
  - timing: `created_at`, `last_seen_at`, `expires_at`;
  - end: `ended_at`, `end_cause`.
- **`app_launch_ticket`:** `hash`, `user_id`, `console_session_id`, `target`,
  `expires_at`, `used_at`.
- **`companion_tool`:** `id`, `package`, `version`, `port`, `system_user`,
  `status`.

## UI

The mockups show the full flow:

- **[App access](mockups/access.html)** (Admin → App access) has five tabs:
  - **Web UIs:** sign-in method, gateway address, Open, and a configure drawer
    with role mapping.
  - **Databases:** grouped by engine, with the clients each opens in, tiers,
    the admin password's vault item and rotation age; a drawer for tiers,
    role-to-tier mapping and rotation.
  - **Companion tools:** cards with status, licence, address, system user and
    memory, plus install and settings.
  - **Sessions:** who has what open, with End and End all.
  - **Gateway:** address mode, session limits, identity headers and audit.
- **[launch.html](mockups/launch.html)** is the new tab on the gateway origin.
  - It shows each step as it completes: access checked, credential unsealed
    ("stays on the server"), signed in, opening.
  - It has states for MFA step-up with a reason, no access, an already used or
    expired link, and an app that is not running.
- **[Applications](mockups/apps.html)** gains a **Databases** section and an
  **SSO** marker on web UIs that open signed in. Tiles open the Open menu.
- **[Service page](mockups/service.html?id=w7)** gains a primary **Open ▾**
  button and a **Web UI & access** tab:
  - The menu lists the service's web UIs and database clients, with the tier
    the user would get and a link to open as superuser.
  - The tab shows its UIs, tiers and open sessions.

## Phases

1. **Gateway and the core path.**
   - The gateway listener in separate-origin mode, launch tickets, app
     sessions, and the trusted-header adapter.
   - Grafana, pgAdmin, and DB Studio for SQL Server and PostgreSQL.
   - Vault items at install, the read-only and read/write tiers, and audit.
   - The App access page, launch page and service Open menu.
2. **Breadth and hardening.**
   - phpMyAdmin (hand-off) and ClickHouse Play (injected credential).
   - Redis Commander, superuser tier with step-up and reason, rotation job,
     SQL audit from DB Studio, and the separate-port mode.
3. **Standards and isolation.**
   - Forge as an OIDC provider for apps that support it (Grafana
     `generic_oauth`, Wiki.js, RustFS if it does), which replaces "App's own
     login" where possible.
   - Subdomain-per-app mode, the Adminer option, and LibreDB Studio or WhoDB
     for Redis and MongoDB.

## Risks and open questions

- **CloudBeaver edition boundaries.** SQL Server, header login and API
  provisioning must all be in Community. The spike above decides this; Adminer
  is the fallback.
- **Apps that misbehave under a path** (ClickHouse Play, some SPAs) need
  rewrites or the subdomain mode.
- **Memory on small Forge servers.** DB Studio is opt-in. The tools page shows
  each tool's memory.
- **Shared origin between apps** in modes 1 and 2. This is documented, and
  mode 3 is offered.
- **Windows Forge servers.** The companion tools are Linux-first, in line with
  the Ubuntu-first focus. On Windows, DB Studio's bundled runtime should work;
  phpMyAdmin and Adminer need PHP. To be checked.
- **The `service-orchestration.md` exclusion** has to be amended when the
  decision is accepted.

## Draft decision (add to DECISIONS.md when accepted)

**D-285: App web UIs and database clients open through a single sign-on gateway**

- **Status:** proposed.
- **Decision:** Forge proxies managed app UIs through an access gateway on a
  separate origin (`apps.<host>/<app>/`) and signs users in with a trusted
  header, a session hand-off or an injected vault credential. CloudBeaver
  Community is installed beside the server as DB Studio for engines without a
  web UI, starting with SQL Server.
- **Why:** one login for every tool, no passwords in browsers, and access that
  follows Forge roles. A separate origin keeps app scripts away from the
  console session.
- **Notes:** this amends the exclusion in `service-orchestration.md`. The plan
  is `design/plans/app-sso-gateway.md`.

## Sources

- [Grafana auth proxy](https://grafana.com/docs/grafana/latest/setup-grafana/configure-access/configure-authentication/auth-proxy/)
- [pgAdmin 4 webserver authentication](https://www.pgadmin.org/docs/pgadmin4/9.14/webserver.html)
- [phpMyAdmin configuration: signon](https://phpmyadmin.unm.edu/doc/html/config.html)
- [CloudBeaver reverse-proxy header authentication](https://dbeaver.com/docs/cloudbeaver/Reverse-proxy-header-authentication/)
- [CloudBeaver documentation v26.1](https://dbeaver.com/doc/CloudBeaver_v_26_1.pdf), [v26.3](https://dbeaver.com/doc/CloudBeaver_v_26_3.pdf)
- [Adminer](https://www.adminer.org/) and [Adminer 5.0.0 release notes](https://newreleases.io/project/github/vrana/adminer/release/v5.0.0)
- [LibreDB Studio](https://github.com/libredb/libredb-studio)
- [WhoDB](https://github.com/clidey/whodb)
- [RedisInsight licence (SSPL)](https://github.com/redis/RedisInsight)
