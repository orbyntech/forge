# Decision log

Architecture and dependency decisions, one short entry each, in number
order. Code comments and documents cite entries by number (`D-143`), so
numbers and titles never change.

- **Format.** Each entry has a **Status**, the **Decision**, the reason
  (**Why**) and optional **Notes**. Aim for about 100 words.
- **Adding one.** Use the next number at the end of the file. When a decision
  changes, add a new entry and name it in the old entry's status. Never
  renumber or delete.
- **Full text.** Entries D-001 to D-206 were condensed on 2026-12-03 (D-207).
  Their original text, with the background, measurements and options that
  were cut here, is in
  [`design/decisions/archive-2026-12.md`](design/decisions/archive-2026-12.md).
- **Gaps.** D-048, D-049, D-088, D-089, D-090 and D-155 were never used.

## Later changes to keep in mind

Older entries are kept as they were decided. These later decisions change how
many of them read:

| Decision | What it changed across older entries |
| --- | --- |
| D-100 | WireGuard remote access is gone (D-045, D-092); port tunnels are the only way in |
| D-134 | `[security] require_mfa` defaults to `false`. Where an older entry says an operation "needs MFA", that holds only when it is turned on |
| D-138 | The levels are Project, Environment and Service everywhere. Older entries still say app group, application and namespace (`/app-groups`, `Application`, `AppGroup`), and the `job` runtime no longer exists |
| D-139 | The migrations were squashed into `0001_initial.sql`. Migration numbers in older entries (`0009` to `0015` and earlier) name files that were folded into it |
| D-141, D-142 | Analytics work moved from `forge-server` into `forge-analytics-worker`, and agents upload their spool to the worker directly |
| D-144 | DuckDB is the default analytics engine |
| D-153, D-165, D-166 | GitHub-hosted runners only; `master` is the only long-lived branch (D-153 still mentions `develop`); Linux releases build natively in Alpine with a prebuilt DuckDB, not with `cross` (D-151) |
| D-180 | Object Storage was removed (D-106, D-107, D-108 and D-170 are withdrawn). D-109 still lists the `forge storage object-*` commands |

## Index

| Entry | Title | Status |
| --- | --- | --- |
| D-001 | Hexagonal core with ports in `forge-core` | In force |
| D-002 | `sqlx::Any` with one portable migration set | In force |
| D-003 | Roles as Cedar templates linked per binding | In force |
| D-004 | Agent link: hyper HTTP/2 + `prost` messages, not tonic | In force |
| D-005 | `ring` as the single crypto provider | In force |
| D-006 | Passkeys behind a trait; `webauthn-rs` deferred | Superseded |
| D-007 | Plugins: one runner process per invocation, no WASI | In force |
| D-008 | Replay protection survives agent restarts | In force |
| D-009 | Revocation checked in the application layer | In force |
| D-010 | License policy | In force |
| D-011 | Product license placeholder | In force |
| D-012 | Advisory exceptions and dependency upgrades | In force |
| D-013 | Organization renamed to Workspace; one workspace per deployment | In force |
| D-014 | Clusters and multi-parent authorization | In force |
| D-015 | Credential-based node onboarding | In force |
| D-016 | One workspace per deployment; Environment renamed to Namespace; node roles | In force |
| D-017 | Browser SSH terminal with an SSH user CA | In force |
| D-018 | App Store: compiled-in recipes run by a root helper service | In force |
| D-019 | Containers through the helper and the Docker Engine API | In force |
| D-020 | Applications and environment delivery | In force |
| D-021 | Settings and personal API keys | In force |
| D-022 | Sites (Nginx) and DNS (PowerDNS) through the node helper | In force |
| D-023 | Live node telemetry in memory, "watched" nodes report faster | In force |
| D-024 | Terminal sessions at the shell level; pop-outs relay over BroadcastChannel | In force |
| D-025 | Step-up MFA, confirmed revocation, display names | In force |
| D-026 | `dev_skip_mfa` for local development | In force |
| D-027 | Cluster profiles: orchestrator, overlay network, ingress layout | Superseded |
| D-028 | Swarm workers join later, without exposing the join token | Superseded |
| D-029 | Namespaces belong to a cluster; the UI is cluster-scoped | In force |
| D-030 | Forge-managed cluster network (fabric) | In force |
| D-031 | Credential vault for people (passwords revealed to platform admins) | In force |
| D-032 | Bundled SQLite advisory (RUSTSEC-2026-0459) accepted until sqlx ships a fix | In force |
| D-033 | No container orchestrator: Nginx profiles on the Forge cluster network | In force |
| D-034 | Endpoint certificates and DNS failover | In force |
| D-035 | Packages come from repositories; Forge tracks builds and offers updates | In force |
| D-036 | Packages on RHEL and Windows; cluster names through hosts files | In force |
| D-037 | Self-contained releases and one-click self-update | In force |
| D-038 | Migrations squashed into one file before the first release | In force |
| D-039 | Local release feed for lab testing | In force |
| D-040 | Usernames, and a generated first administrator | In force |
| D-041 | Object storage: managed RustFS and connected S3 services | In force |
| D-042 | Object storage high availability with distributed RustFS; no Garage | In force |
| D-043 | File explorer: one file service, roots, confinement on the node | In force |
| D-044 | File transfer over agent heartbeats until a streaming channel exists | In force |
| D-045 | Remote access through WireGuard access gateways | Superseded |
| D-046 | Onboarding console, cluster placement at enrollment, cluster handover | In force |
| D-047 | Cancel stops the work, not only the job record | In force |
| D-050 | CodeMirror 6 for the file editor instead of Monaco | In force |
| D-051 | Forge-managed SFTP gateway for temporary file access | In force |
| D-052 | Agent self-update as a signed command with pinned checksums | In force |
| D-053 | The helper swaps the binaries; the agent confirms after a heartbeat | In force |
| D-054 | Watchdog rollback on a crash loop or a 5-minute deadline | In force |
| D-055 | Passkeys with an in-house WebAuthn verifier | In force |
| D-056 | Namespaces live in clusters; projects are removed | In force |
| D-057 | File manager essentials: selection, permissions, archives, previews | In force |
| D-058 | Compose stacks run Docker's own Compose plugin; YAML parsed on the server only | In force |
| D-059 | Stack policy: refuse, or require an MFA-guarded admin permission | In force |
| D-060 | Stack services register as applications; exposure reuses Sites | In force |
| D-061 | MCP is served by forge-server over Streamable HTTP, with curated tools | In force |
| D-062 | Connector identity: dynamic registration, console consent, audience-bound tokens | In force |
| D-063 | Agent modes are enforced on the server; agents never hold MFA | In force |
| D-064 | MFA is the operator's choice per installation; self-hosted login challenge | In force |
| D-065 | Custom Nginx blocks use a directive allowlist and need server.command | In force |
| D-066 | Uploaded certificate keys need certificate.use and go only to the site's edges | In force |
| D-067 | The forge CLI ships in every release as raw binaries per target | In force |
| D-068 | The root helper verifies Forge's signature itself | In force |
| D-069 | Browser terminal certificates are bound to one node | In force |
| D-070 | Command kinds an operator removed stay removed | In force |
| D-071 | Canary rollouts are a durable parent job over ordinary agent updates | In force |
| D-072 | CLI device sign-in (RFC 8628) and step-up for bearer sessions (RFC 9470) | In force |
| D-073 | Ask mode: agent changes become approvals that run as the approving person | In force |
| D-074 | Idempotency-Key on mutations: stored, sealed outcomes per person | In force |
| D-075 | CLI terminal and exec through the SSH broker, with a revocable session registry | In force |
| D-076 | `forge update`: signed self-update of the CLI, verified like the server's | In force |
| D-077 | Typed OpenAPI schemas from the handlers' own types; schemars stays in the server | In force |
| D-078 | Terminal accounts: discovered by the helper, created as root, saved on enroll | In force |
| D-079 | Windows nodes: install.ps1 and a ForgeAgent service, LocalSystem for now | In force |
| D-080 | Process actions on Linux and Windows nodes, without new unsafe code | In force |
| D-081 | Each native app runs as its own readable account (Linux); Windows workload accounts planned | In force |
| D-082 | Plain deploy stays without MFA; container mounts outside the app folder need stack.privileged | In force |
| D-083 | File access on a native app's folder runs as the app's account (Linux) | In force |
| D-084 | Fleet-wide local names in every node's hosts file | In force |
| D-085 | Observations: one shared record of health evidence, with an ordered transition feed | In force |
| D-086 | Access profiles and service accounts (issue #13, phase 1) | In force |
| D-087 | Alerts: a reusable rule engine, durable alarm episodes, evaluation separate from notification | In force |
| D-091 | Port tunnels: a relay through the control plane, dialled back by the node | In force |
| D-092 | Remote access redesign: reachable gateway addresses, real network addresses, generated keys | Superseded |
| D-093 | Object stores: the node is the failure unit; data deletion needs an ownership marker | In force |
| D-094 | Migrations squashed into one initial migration before the first release | In force |
| D-095 | Native apps are prepared on placement and get an automatic app root | In force |
| D-096 | Readable CLI output: colour, key/value views, YAML/XML, paging (MOP E-01–E-04) | In force |
| D-097 | Elevated tokens: per-token MFA powers for automation (amends D-021, D-064, D-086) | In force |
| D-098 | Version choice for self-update, upgrades only, agents follow, migration guard (amends D-037) | In force |
| D-099 | `forge-server enroll-token`: local enrollment for the installer | In force |
| D-100 | Service-scoped port tunnels replace WireGuard remote access | Amended by D-332 |
| D-101 | Container page: shell inside a container without MFA, environment values with MFA | In force |
| D-102 | Applications group environments (app_groups) | In force |
| D-103 | Replica or standby when a service runs on several nodes; ingress from the service page | In force |
| D-104 | Self-update watchdog counts agent restarts; the update job fails on a rollback | In force |
| D-105 | Configured HTTP and TCP health checks run on the nodes; policies are pushed and reconciled by revision | In force |
| D-106 | Buckets attached to applications: a tagged vault item, injected at deploy | Withdrawn |
| D-107 | An object store can belong to an environment | Withdrawn |
| D-108 | Bucket grants: one person, one bucket, through Forge | Withdrawn |
| D-109 | The CLI drives a deployment end to end; a container deploy installs Docker Engine | In force |
| D-110 | Alarm notifications: channels, policies and an outbox with durable delivery (issue #11, slice 3) | In force |
| D-111 | Command health checks run in the root helper by reference; vault header values are fetched per check; target rules hold at probe time (issue #12, slice 3b-3) | In force |
| D-112 | Silences and maintenance windows hold back notifications, never evaluation (issue #11, slice 4) | In force |
| D-113 | Email notifications via lettre; allow 0BSD for quoted_printable only (issue #11) | In force |
| D-114 | Container shells run through the agent link and the root helper | Amended by D-332 |
| D-115 | Postgres runs a patched copy of migration 1, with the original checksum | In force |
| D-116 | Local-names sync: debounced passes, shared lists, batched reads (amends D-084) | In force |
| D-117 | Policy recipients: email people by user and role, resolved per alarm (issue #11) | In force |
| D-118 | Alert subjects for nodes, services, databases and certificates; rule templates (issue #11) | In force |
| D-119 | Alert emails carry a designed HTML part next to the plain text (issue #11) | In force |
| D-120 | Runtime public address; Forge published on a domain through an ingress; Settings and Profile | In force |
| D-121 | Application Explorer: a view of `/app-groups`, joined in the browser (issue #74) | In force |
| D-122 | Direct port tunnels over the node's SSH (issue #35, phase 2) | In force |
| D-123 | User groups, held-over grant checks and service-level authorization (issue #13, phase 2) | In force |
| D-124 | Restricted personal access tokens (issue #13) | In force |
| D-125 | Docker Engine API over mutual TLS | In force |
| D-126 | YAML deployments and release orchestration of services (issue #73) | In force |
| D-127 | Two databases: operational and analytics | In force |
| D-128 | Seq-compatible application logs | In force |
| D-129 | Removing a node deletes it; no soft delete | In force |
| D-130 | Cross-platform developer scripts in Python; sccache per machine | In force |
| D-131 | Public website and docs at forge.orbyntech.com; free binaries, private source | In force |
| D-132 | RHEL-family parity checks and arm64 in CI | In force |
| D-133 | Release archives are hashed in a stream, not in memory | In force |
| D-134 | MFA is each user's choice by default | In force |
| D-135 | Log ingest is batched across requests | In force |
| D-136 | Analytics retention and resource limits change at runtime | In force |
| D-137 | Every Docker container's logs and metrics are collected | In force |
| D-138 | One vocabulary: Project → Environment → Service | In force |
| D-139 | One baseline migration; fresh database for this release | In force |
| D-140 | Engine limits without cgroups | In force |
| D-141 | The analytics worker process | In force |
| D-142 | Agent spools and direct upload to the analytics worker | In force |
| D-143 | The DuckDB analytics store | In force |
| D-144 | DuckDB is the default analytics engine, tuned for 100 nodes | In force |
| D-145 | Analytics hardening: once per table in ClickHouse, current certificates, agent fds | In force |
| D-146 | Forge's own versions: pre-releases below the release, outdated means older (amends D-039, D-098) | In force |
| D-147 | The agent folder's MANIFEST.json names the version on offer (amends D-037, D-098) | In force |
| D-148 | Typed refusals: rollouts skip nodes that cannot take an update (amends D-071) | In force |
| D-149 | Self-update capability in node facts, update verdicts, grouped Update agents dialog | In force |
| D-150 | Crash-safe agent swap: lock, intent marker, fsync, hash idempotency, downgrade refusal (amends D-053, D-054) | In force |
| D-151 | Release pipeline and installers for the first DuckDB release (amends D-037) | In force |
| D-152 | CI on one shared runner: light verification, heavy releases one at a time (amends D-151) | In force |
| D-153 | Open source under Apache-2.0, one public repository (supersedes D-131's licensing and release split, and D-152's runner setup) | In force |
| D-154 | Cluster modes: Default and Docker Swarm (supersedes D-033) | In force |
| D-156 | Deployment strategies on Docker Swarm | In force |
| D-157 | Docker images, volumes and networks through the node's helper | In force |
| D-158 | Container registries | In force |
| D-159 | Deploy webhooks | In force |
| D-160 | Compose app templates | In force |
| D-161 | Address lists and API-wide rate limits | In force |
| D-162 | New release signing key for the public repository | In force |
| D-163 | The website moves to its own repository | In force |
| D-164 | The repositories belong to the orbyntech organization | In force |
| D-165 | One branch: master | In force |
| D-166 | Faster release builds: native Alpine builds and a prebuilt DuckDB | In force |
| D-167 | Any-address control plane | In force |
| D-168 | Deploy webhooks: signed tags only, durable replay protection | In force |
| D-169 | Ingress endpoints: one list, typed features, read-only main config | In force |
| D-170 | Object stores: Docker settings, discovery and adoption of any RustFS container, keys kept in RustFS IAM | Withdrawn |
| D-171 | Docker Swarm end to end: stacks, secrets, shared network, mesh addresses, conversion | In force |
| D-172 | Container addresses come from the node's instance block via a routed Docker bridge; no per-container WireGuard; Docker 28 minimum | In force |
| D-173 | forge-dns: a standalone cluster DNS binary on hickory | In force |
| D-174 | forge.stack.yaml and the stack.rollout job | In force |
| D-175 | Cluster names for stack services and replicas, served by forge-dns on every fabric node | In force |
| D-176 | Service orchestration in native mode, step 1: a complete, typed container spec | In force |
| D-177 | Service orchestration in native mode, step 2: the service reconciler and node drain | Amended by D-329 |
| D-178 | Service orchestration in native mode, step 3: Compose / Swarm format services files | In force |
| D-179 | Service orchestration in native mode, step 3a: secrets and configs as files from the credential vault | In force |
| D-180 | Object Storage removed; any running container can be adopted as a service | In force |
| D-181 | Attaching vault items with an elevated API key (amends D-179 and D-171) | In force |
| D-182 | Registry credentials on service deploys | In force |
| D-183 | Password recovery: server-host reset and reset links through system email | In force |
| D-184 | Used authenticator codes are stored, and enrollment uses one up | In force |
| D-185 | Log ingest keys are also kept sealed, so admins can reveal them | In force |
| D-186 | Adopting an existing systemd unit as a native service | In force |
| D-187 | Managed log keys, injected into a service's environment on request | In force |
| D-188 | Syslog and GELF on the node, attributed by name | In force |
| D-189 | Log files tailed by the node's helper, only inside the service's own folders | In force |
| D-190 | Log signals: personal saved log filters | In force |
| D-191 | Service output is collected only for services marked for it | In force |
| D-192 | The cluster network never becomes a stack container's default gateway | In force |
| D-193 | A webhook may reuse an earlier MFA approval of a service's privileged settings | In force |
| D-194 | Converting a service into a compose stack moves its variables on the server | In force |
| D-195 | The server follows moving image tags itself | In force |
| D-196 | Stored logs can be purged | In force |
| D-197 | A stack webhook's tag is the stack's `FORGE_TAG` | In force |
| D-198 | Single-container services may mount `/etc` folders read-only as a privileged setting | In force |
| D-199 | Tag watches re-check their registry, follow their deploys and keep a credential to its registry | In force |
| D-200 | Compose stacks use Forge's registry credentials, adopted services follow their container, a domain belongs to one site | In force |
| D-201 | Compose stacks can watch their image tags | In force |
| D-202 | The CLI keeps a local, redacted command history | In force |
| D-203 | Site domains are unique per workspace in the database | In force |
| D-204 | Tag watches deploy the digests they read; watch loops are split | In force |
| D-205 | Stack nodes record their deployed images; adopted containers are tracked by id | In force |
| D-206 | One batched runtime read per node for the console | In force |
| D-207 | The decision log holds short entries; the full text of D-001 to D-206 is archived | In force |
| D-208 | Feature logic moves out of `forge-server` into service crates | In force |
| D-209 | Dependency checks run daily on `master`, and on pull requests only when dependency files change | In force |
| D-210 | The prebuilt DuckDB artifact also holds the CLI's dependencies | In force |
| D-211 | DuckDB's C++ is cached with sccache outside releases | In force |
| D-212 | Releases keep fat LTO (thin LTO measured) | Decided: keep fat LTO |
| D-213 | The enrollment limit per address is a config-file setting | In force |
| D-214 | An idle heartbeat is held for a random 80–100 % of `heartbeat_hold_secs` | In force |
| D-216 | REST bodies shared by the server and the CLI live in `forge-api-types` | In force |
| D-280 | The console's linter runs from its own package, `src/console/lint` | In force |
| D-281 | Console unit tests run with Vitest in Node | In force |
| D-292 | A Swarm service cannot publish a port on one address | In force |
| D-293 | A changed machine hostname is shown, and a person accepts it | In force |
| D-294 | Applying a site warns about outside certificates it can stop from renewing | In force |
| D-295 | An agent update refreshes forge-dns where it is installed | In force |
| D-296 | A service acts only on a container Forge deployed for it | In force |
| D-297 | Admins query the analytics store with SQL | In force |

## Entries

## D-001 Hexagonal core with ports in `forge-core`

**Status.** In force.
**Decision.** Repository and authorizer traits live in `forge_core::ports`. Services depend only on these traits, `forge-store` implements them, and `forge-server` is the single composition root.
**Why.** Jobs, audit, identity and plugins all need storage and authorization, and later phases add PostgreSQL, KMS and OpenBao. Ports make adapters swappable and allow fakes in tests.
**Notes.** The `async_trait` boxing overhead is accepted as negligible next to I/O.

## D-002 `sqlx::Any` with one portable migration set

**Status.** In force.
**Decision.** The store uses `AnyPool` with runtime queries (no compile-time `query!`, which needs a live database) and a shared SQL subset: `$n` placeholders, `TEXT`/`BIGINT` only, flags as 0/1, epoch-ms timestamps, `ON CONFLICT` and `RETURNING`.
**Why.** SQLite is the default and PostgreSQL sits behind a feature, and both must run the same migrations.
**Notes.** There are no native JSON or UUID types; values are parsed in Rust. The `postgres` feature only adds the driver.

## D-003 Roles as Cedar templates linked per binding

**Status.** In force.
**Decision.** Roles are action groups. Each role binding links a role template (`principal == ?principal, resource in ?resource`). Guardrails are `forbid` policies. All policies are strictly validated at startup.
**Why.** Roles are scoped to resources across Platform, Org, Tenant, Project and Env. Granting or revoking becomes a link or unlink that is auditable and needs no policy text edits.
**Notes.** Requests that do not fit the schema fail closed.

## D-004 Agent link: hyper HTTP/2 + `prost` messages, not tonic

**Status.** In force.
**Decision.** Agent messages are `prost` derives in `forge-proto`, with a reference `.proto` kept in sync for other languages. The transport is hyper HTTP/2 over rustls, using request/response heartbeats that carry pending commands.
**Why.** `protoc` is not available on all build hosts, and tonic adds tower layers and code generation. This gives no build-time protoc, fewer dependencies and a smaller agent.
**Notes.** Moving to tonic streaming later is a transport swap; the message types stay. Measured memory is in BENCHMARKS.md.

## D-005 `ring` as the single crypto provider

**Status.** In force.
**Decision.** rustls, tokio-rustls and rcgen use `ring`. `ring` also provides SHA-256, HMAC (TOTP), AES-256-GCM (envelope encryption), Ed25519 (command and audit signatures) and the CSPRNG, so there is no separate RustCrypto stack.
**Why.** The default rustls provider (aws-lc-rs) needs cmake and NASM on Windows and carries extra licenses, and the plan says "no OpenSSL".
**Notes.** `ring` is licensed Apache-2.0 AND ISC; ISC is allowed in `deny.toml`.

## D-006 Passkeys behind a trait; `webauthn-rs` deferred

**Status.** Superseded by D-055.
**Decision.** `forge-identity` defines a `PasskeyVerifier` port and exposes the capability as `auth.passkeys: false`. TOTP MFA ships now. The choice between `webauthn-rs` and a pure-Rust WebAuthn verifier was left as an open question for the owner.
**Why.** `webauthn-rs` depends on `openssl`, which conflicts with D-005 and the "no OpenSSL" rule, and such dependencies need approval first.

## D-007 Plugins: one runner process per invocation, no WASI

**Status.** In force.
**Decision.** The host spawns `forge-plugin-runner` once per invocation and talks line-delimited JSON over stdio. The runner links only the `forge:plugin/host` interface. Budgets are Wasmtime fuel, an epoch deadline, a memory limit (trap on grow failure), an output cap and a wall-clock kill from the host.
**Why.** Installed does not mean running: inactive plugins must cost nothing, and a crash must stay isolated.
**Notes.** Each call pays a small spawn latency; pooling is a later optimisation. OS-level cgroup and Job Object limits are designed but not in Phase 1.

## D-008 Replay protection survives agent restarts

**Status.** In force.
**Decision.** Commands carry `issued_at` and `expires_at` (TTL of at most 5 minutes) and a nonce. The agent rejects anything issued before its own start time minus the allowed clock skew, and anything already in its bounded nonce cache.
**Why.** An in-memory replay cache is lost on restart, so a restart could otherwise be used to replay a captured command.
**Notes.** After a restart the control plane re-issues commands that are still needed.

## D-009 Revocation checked in the application layer

**Status.** In force.
**Decision.** Agent certificates are short-lived (24 h) and renewed at two thirds of their lifetime. A revocation table is checked on every agent request by certificate serial.
**Why.** rustls supports CRLs, but rebuilding TLS configurations for each revocation is heavy.
**Notes.** Revocation takes effect on the next request, which is less than one heartbeat.

## D-010 License policy

**Status.** In force.
**Decision.** `deny.toml` allows MIT, Apache-2.0, BSD-2-Clause and BSD-3-Clause, plus the permissive equivalents ISC, Unicode-3.0, Zlib, CC0-1.0, BSL-1.0 and CDLA-Permissive-2.0 (root certificate data only). Copyleft is denied.
**Why.** The dependency tree needs these permissive licenses in addition to the literal "MIT, Apache-2.0 or BSD" rule.
**Notes.** The additions were flagged for owner sign-off.

## D-011 Product license placeholder

**Status.** In force.
**Decision.** `Cargo.toml` says `Apache-2.0`. The product license (open-core, AGPL or source-available) is still an open decision in the plan.
**Why.** Tooling needs a license value to work.

## D-012 Advisory exceptions and dependency upgrades

**Status.** In force.
**Decision.** Upgrade to Wasmtime 49 (the newest release that builds on the current stable toolchain; 50 needs rustc 1.97) and to `zbus` 6. Ignore RUSTSEC-2023-0071 (`rsa`, pulled in by `openidconnect`) with a recorded reason.
**Why.** Wasmtime 38 had several sandbox advisories and the `zbus` 5 helper crates are unmaintained. The Marvin attack targets RSA private-key operations, while Forge only verifies IdP signatures with public keys and never holds an RSA private key.
**Notes.** Re-evaluate the `rsa` exception when a patched release ships, and move to Wasmtime 50 or later when the toolchain reaches 1.97.

## D-013 Organization renamed to Workspace; one workspace per deployment

**Status.** In force.
**Decision.** "Org" was renamed "Workspace" end to end (types, Cedar, `/api/v1/workspaces`, migration 0002). The UI hides workspaces: `init` creates one and the console uses it implicitly. The backend keeps the entity as the internal root for policy and audit scoping.
**Why.** The product unit is a deployed control plane reached at its own URL, so a workspace switcher added a layer users do not need.
**Notes.** Multi-workspace hosting stays possible later without a data migration.

## D-014 Clusters and multi-parent authorization

**Status.** In force.
**Decision.** A Cluster is a named group of nodes inside the workspace. `ResourceRef` carries a small parent graph, and the Cedar entity slice is built from it. Role bindings may be scoped to a cluster.
**Why.** A node can belong to a cluster and to an environment at the same time, so a single parent is not enough.

## D-015 Credential-based node onboarding

**Status.** In force.
**Decision.** Forge probes the node and shows its host key. After the user confirms the fingerprint, the credential is sealed in a vault table with a one-hour TTL. The `node.bootstrap` job uploads the manual installer, runs it with sudo, waits for the agent, then purges the credential unless the user kept it. This needs the new MFA-guarded `node.onboard` action. SSH is `russh` (ring backend) in `src/forge/crates/adapters/forge-ssh`, server-side only.
**Why.** Users want to hand Forge a fresh VM's sudo login and have the node join automatically.
**Notes.** Afterwards the node is managed only through the agent's mTLS identity. Windows uses the manual installer.

## D-016 One workspace per deployment; Environment renamed to Namespace; node roles

**Status.** In force.
**Decision.** The API is flat (`/api/v1/clusters`, `/nodes/…`, `/projects`, `/namespaces`, `/enrollment-tokens`). The single workspace, created by `forge-server init`, is resolved by the `Ws` extractor and stays as the Cedar root and the scope of `workspace:<id>` role bindings; `GET /api/v1/workspace` returns it. Environment is renamed to Namespace end to end (migration `0004_namespaces.sql`). Nodes have a role, `control` or `worker`; the first agent to enroll over loopback becomes the control node.
**Why.** A deployment is the workspace, users think of test and staging as namespaces, and the Forge host should be a managed node.
**Notes.** `workspace_id` stays in the data model; multi-workspace hosting would need a new decision.

## D-017 Browser SSH terminal with an SSH user CA

**Status.** In force.
**Decision.** Forge holds an Ed25519 SSH user CA (`data_dir/keys/ssh_user_ca`) that the node installer makes `sshd` trust. Per session it signs a five-minute certificate for a fresh key whose only principal is the requested login, connects with russh using the node's pinned host key, and relays a PTY over a same-origin WebSocket whose first frame must carry the CSRF token. Authorization is `terminal.open` (MFA guardrail). Endpoints live in `node_ssh` (migration 0005).
**Why.** A stolen long-lived per-node key would work until rotated, and relaying through the agent would enlarge the agent.
**Notes.** Nodes must be reachable from the control plane on their SSH port.

## D-018 App Store: compiled-in recipes run by a root helper service

**Status.** In force.
**Decision.** `src/forge/crates/protocol/forge-catalog` holds package manifests and one POSIX shell recipe per package, compiled into the control plane and the node helper. The wire command `PackageAction {package, version, action, params}` carries no script. The agent (allowlist entry `package`) forwards it to `forge-agent-helper serve`, a root service on `/run/forge-agent-helper.sock` (`root:forge-agent 0660`), which validates against its own catalog and runs one recipe at a time with a 45-minute limit. The `package.action` job waits up to 50 minutes and records the outcome in `installations`. `package.manage` is MFA-guarded.
**Why.** Installs need root while the agent stays unprivileged, and a compromised control plane must not be able to send scripts.
**Notes.** Generated secrets stay in `/etc/forge/pkgs/<id>.env`. Recipe changes ship with agent releases.

## D-019 Containers through the helper and the Docker Engine API

**Status.** In force.
**Decision.** Container management is built in for nodes that have Docker. The root helper speaks the Docker Engine API over `/var/run/docker.sock` with hyper (its `http1` feature, no new crate) and exposes a closed set of operations. `ContainerAction` is a new wire command (allowlist entry `container`). Reads need `server.manage`; changes need the new `container.manage` action, which is not MFA-guarded because it covers routine operations with no exec or run. Quick operations run inline in the agent; image pulls run in the background.
**Why.** Going through the helper keeps the agent out of the `docker` group.
**Notes.** Creating arbitrary containers is not exposed; containers come from App Store packages and, later, from Applications.

## D-020 Applications and environment delivery

**Status.** In force.
**Decision.** An application belongs to a namespace and is a service, job or container described by `forge_catalog::AppSpec`. Secret environment values are sealed with the vault envelope (AAD `app:<id>:env:<key>`), never returned, and unsealed only into the signed `AppAction` command. The helper writes `/etc/forge/apps/<ns>/<app>.env` (0600), used as `EnvironmentFile=` and as the container environment. Native apps run as a per-app system user; without systemd, `forge-agent-helper supervise` keeps services running. Authorization is `deploy` on the namespace, plus `server.manage` to place an app on a node.
**Why.** Values may not contain line breaks, so one file format serves systemd and Docker.
**Notes.** Releases, artefacts and blue-green switching come later.

## D-021 Settings and personal API keys

**Status.** In force. Changed or extended later by D-097.
**Decision.** Instance settings are a key/value table (`settings`); bootstrap values stay in `forge.toml` and are shown read-only. Applications reference settings as `${forge.settings.<key>}`, expanded at deploy time. Personal API keys (`api_keys`, migration 0008) have the form `fk_<prefix>_<secret>`, are stored as SHA-256 and may expire. They authenticate as their owner with `mfa = false`. OIDC providers are configured in `forge.toml` (secrets from the environment) and displayed in the console.
**Why.** With `mfa = false`, an API key cannot perform MFA-guarded actions and cannot mint further keys.
**Notes.** Editing OIDC providers from the console would need the client secret in the vault and is deferred.

## D-022 Sites (Nginx) and DNS (PowerDNS) through the node helper

**Status.** In force.
**Decision.** A site is a typed `forge_catalog::SiteSpec` rendered by the node helper, plus an optional custom block in its own include file. Each apply writes both files, runs `nginx -t`, reloads, and restores the previous files on failure. TLS uses certbot HTTP-01. DNS uses the PowerDNS HTTP API on the DNS node, through the helper; sites can publish A/AAAA records round-robin or active/standby. The new MFA-guarded `proxy.manage` action covers applying sites and DNS changes.
**Why.** The PowerDNS API key is read from the node's package env file and never leaves the node.
**Notes.** Code-loading directives are refused in custom blocks.

## D-023 Live node telemetry in memory, "watched" nodes report faster

**Status.** In force.
**Decision.** Agents attach a `NodeMetrics` sample to each heartbeat. The control plane keeps an in-memory ring of 3,600 samples per node. Reading a node's metrics marks it watched for 20 s; watched nodes get a 2 s long-poll hold instead of 25 s and are woken immediately. A new read-only agent command `probe` (wire tag 18) pings peers (cluster members plus the control node) from the node, falling back to a TCP connect.
**Why.** Charts are live without a separate stream.
**Notes.** Metrics history is lost on restart and there is no alerting.

## D-024 Terminal sessions at the shell level; pop-outs relay over BroadcastChannel

**Status.** In force.
**Decision.** Terminal sessions belong to a provider in the application shell and render in a bottom dock. A pop-out window mirrors a session through a per-session `BroadcastChannel`: the main window keeps the WebSocket, forwards output, accepts input and resizes, and sends a serialized scrollback (`@xterm/addon-serialize`, MIT) when the window opens.
**Why.** Navigation never closes a session, and a pop-out needs no second SSH connection or server-side session handover.
**Notes.** Closing the main window ends mirrored sessions; the pop-out can then reconnect on its own.

## D-025 Step-up MFA, confirmed revocation, display names

**Status.** In force. Extended later by D-293.
**Decision.** Denials caused only by the MFA guardrail are reported as `step_up_required`. `POST /auth/step-up` verifies a TOTP code and replaces the session with an MFA-verified one (throttled and audited), and the console retries the request. Revoking a node requires the exact machine hostname and, for users with an authenticator, a fresh code; the server checks both. Nodes get an optional `display_name` (migration 0010).
**Why.** The hostname stays the identity used for probes and SSH, so a display name is kept separate from it.

## D-026 `dev_skip_mfa` for local development

**Status.** In force. Changed or extended later by D-064.
**Decision.** An opt-in configuration flag treats interactive sessions as MFA-verified. It is rejected at start-up unless `public_url` is a loopback address. It logs a warning, is advertised as the `dev.skip_mfa` capability (the console shows a banner) and never applies to API keys. The lab enables it.
**Why.** Local development and the WSL lab should not need an authenticator.
**Notes.** A deployment behind a reverse proxy cannot enable the flag by accident, because its public URL is not loopback.

## D-027 Cluster profiles: orchestrator, overlay network, ingress layout

**Status.** Superseded by D-033: Swarm and K3s were removed.
**Decision.** Each cluster gets one profile (migration 0011, `forge_catalog::ingress::ClusterProfile`): an orchestrator (`swarm` by default, `k3s` or `none`), an overlay network and an ingress layout of `standalone`, `active_standby` (keepalived VRRP virtual IP, or DNS) or `active_active`. Forge does no IPAM; the subnet is handed to Swarm or K3s. The node helper renders Nginx and keepalived configuration from typed values through a new `ingress` agent command. Saving needs `workspace.manage` on the cluster; applying needs `proxy.manage` on each edge and `container.manage` on the Swarm manager.
**Why.** Endpoints (sites) can belong to a cluster and take their edges from the profile.
**Notes.** The VRRP PASS value is generated per cluster and kept server-side.

## D-028 Swarm workers join later, without exposing the join token

**Status.** Superseded by D-033: Swarm and K3s were removed.
**Decision.** The setup wizard installs Docker on every member and initialises Swarm on the chosen manager, but does not join the other members yet. The planned next step was a dedicated join job that seals the token in the vault on the manager's side, or relays it agent to agent.
**Why.** Every agent command result is persisted with its job, so fetching the worker join token through a command would store a secret in the database.

## D-029 Namespaces belong to a cluster; the UI is cluster-scoped

**Status.** In force.
**Decision.** A namespace gets an optional `cluster_id` (migration 0012). A namespace is a family of services (applications) that runs in one cluster. The sidebar has a cluster section with a cluster switcher and Overview, Nodes, Services and Ingress pages, all filtered to that cluster. "All services" and "All nodes" remain fleet-wide views.
**Why.** Services, their nodes and their ingress always live inside one cluster, so browsing them per cluster matches how they are run.
**Notes.** Existing namespaces stay unassigned (`cluster_id` NULL) until they are added to a cluster with "Add existing namespace".

## D-030 Forge-managed cluster network (fabric)

**Status.** In force.
**Decision.** Forge owns cluster addressing itself. Each cluster gets one private subnet (/16 by default, /24 for small clusters) from setting `fabric.pool` (default `10.64.0.0/10`), split into fixed regions by `forge_catalog::fabric::Layout`. Leases are stable and manual pins never move. The default transport is an encrypted WireGuard mesh; "routed" mode is an unencrypted opt-out for trusted networks. A reconciler converges nodes with idempotent steps and back-off from 30 s to 15 min, submitting `agent.command` jobs as the principal who last pressed "Apply network", re-authorized before every step.
**Why.** The mesh works across clouds and behind NAT without Swarm or K3s, and revoking the principal's rights stops the reconciler.
**Notes.** The owner approved (2026-11-09) WireGuard on member nodes and the `hickory-dns` crate in the agent.

## D-031 Credential vault for people (passwords revealed to platform admins)

**Status.** In force.
**Decision.** The vault also keeps credentials for people: name, username, password, URL, notes, tags and links to nodes, services and clusters. The whole vault is limited to users with a `platform_admin` binding, and refusals are audited. Revealing a password also needs `secret.read` (MFA guardrail) and a browser session; API keys cannot reveal. Each reveal returns one password with `Cache-Control: no-store` and is audited with the item id and name, never the value. Only the password is sealed (envelope encryption, AAD `vault:<id>`); notes are metadata. The UI drops a revealed password after 30 seconds.
**Why.** This is a deliberate, owner-approved exception (2026-11-09) to "no secrets in the browser", so that platform administrators can reveal a password.

## D-032 Bundled SQLite advisory (RUSTSEC-2026-0459) accepted until sqlx ships a fix

**Status.** In force.
**Decision.** Ignore the advisory in `deny.toml` and `.cargo/audit.toml`. At startup the server restricts its data directory (database, WAL, keys) to the service user (`0700`).
**Why.** sqlx 0.8.6 and 0.9.0 both pin `libsqlite3-sys` 0.30, and the fix needs 0.39. Forge opens only its own database, so anyone who could plant a crafted `-wal` file already controls Forge.
**Notes.** Revisit on every sqlx release and drop the ignore once it bundles SQLite 3.54 or later.

## D-033 No container orchestrator: Nginx profiles on the Forge cluster network

**Status.** In force. Supersedes the orchestrator and overlay parts of D-027, and D-028. Changed or extended later by D-154.
**Decision.** Docker Swarm and K3s are removed. Ingress profiles are Nginx only: `ClusterProfile` is `{ingress}`, and saved `orchestrator` and `network` keys are ignored on load. Endpoint targets of kind `app` expand to every node a Forge service is placed on, at the node's fabric address (else its own address), re-resolved on each apply. Upstreams use addresses, not internal names, so edges do not depend on resolver timing.
**Why.** The Forge cluster network (D-030) already gives nodes and services addresses, internal names and encrypted links, so an orchestrator added a second, overlapping network model.
**Notes.** Revisit when a concrete workload needs scheduling across nodes.

## D-034 Endpoint certificates and DNS failover

**Status.** In force.
**Decision.** Uploaded certificates live in `tls_certificates` (migration 0017) and are used with `workspace.manage`. The key is sealed (AAD `tls-certificate:{id}`), unsealed only in the `agent.command` dispatch step, and written `0600` under `/etc/nginx/forge/tls`. With Let's Encrypt each edge issues its own certificate and proxies challenges it does not hold to its peers. An optional PowerDNS node publishes A/AAAA records; a loop checks edges every 15 s, changes health after 3 agreeing results and audits `ingress.dns.failover`. Every 6 h Forge checks expiry and force-renews at 5 days or fewer.
**Why.** No private key travels between edges or to a browser, and records are never emptied when no edge is healthy.
**Notes.** Background work runs as the last applier, re-authorized by the job runner. Uploaded certificates warn at 14 days.

## D-035 Packages come from repositories; Forge tracks builds and offers updates

**Status.** In force.
**Decision.** App Store packages install from the OS package manager; installs without a vendor repository are "manual updates" (no `OS_PKG`). The read-only `versions` action reports the installed build, the repository candidate and `pkg_running`. Builds are ordered with the dpkg algorithm (`forge_catalog::versions`) and classified as revision, patch, minor or major. `POST /installations/{id}/update {build}` accepts only the node's current candidate, and `upgrade` installs exactly that build. Release lines come daily from endoflife.date into `package_releases`. Policy is `notify` by default; `auto_patch` applies revision and patch updates six-hourly.
**Why.** Users need to see per node which package has an update and apply it, while still able to update by hand.
**Notes.** Automatic runs use the principal of the installation's last job and are audited as `package.update`.

## D-036 Packages on RHEL and Windows; cluster names through hosts files

**Status.** In force.
**Decision.** Each package has one recipe for both Linux families, branching on `os_family` (deb or rpm); `UPGRADE_WITH` lists packages released together. Windows uses winget through one PowerShell runner (`_winget.ps1`) run by the agent service, with secrets in `%ProgramData%\Forge\pkgs`. Cluster names reach nodes as a marked hosts-file block kept by the agent, not through a DNS server. When the cluster profile publishes DNS, endpoint-level DNS is not published. Container logs follow with `ContainerAction.since = 5`, a decimal Unix time.
**Why.** Hosts files need no resolver changes and work alike on Linux and Windows. The agent service already runs as LocalSystem, so Windows needs no helper.
**Notes.** Recipes are tested by `scripts/lab/recipe-test.py`. Windows offers only PostgreSQL, Node.js, Temurin and .NET.

## D-037 Self-contained releases and one-click self-update

**Status.** In force. Changed or extended later by D-098, D-147 and D-151.
**Decision.** The console is compiled into `forge-server` (`build.rs` embeds `src/console/dist`), and a release package also carries the plugin runner, agent binaries (`dist/`) and an installer. CI publishes `SHA256SUMS` with an Ed25519 signature; the public key is compiled in as `RELEASE_PUBLIC_KEY` and the private key is the CI secret `FORGE_RELEASE_KEY`. Self-update (`system.update`, MFA step-up, audited) checks the GitHub latest release every 6 h, verifies files against the signed sums, dry-runs the new binary, backs up SQLite with `VACUUM INTO`, swaps by rename keeping `*.prev`, and restarts in place.
**Why.** Releases are self-contained and signed with `ring`, the one crypto provider.
**Notes.** `data/updates/applied.json` counts starts and restores `*.prev` after three failures. Agents are not updated by this.

## D-038 Migrations squashed into one file before the first release

**Status.** In force.
**Decision.** Migrations 0001 to 0018 are squashed into `0001_initial.sql`, in their original order. Later schema changes are new numbered files, and the "never edit a released migration" rule applies from here on.
**Why.** Forge had not yet been released, so the history could still be collapsed.
**Notes.** Databases created before the squash do not start with this build and must be recreated (`scripts/lab/down.sh --reset`, then `up.sh` and `seed.py` in the lab).

## D-039 Local release feed for lab testing

**Status.** In force. Changed or extended later by D-146.
**Decision.** `scripts/setup_testing/` publishes local builds as GitHub-style releases: `publish.ps1` builds in WSL and signs, and `feed_server.py` serves the release API and downloads. Lab servers self-update through the real updater with `[update] feed_url` and `public_key` set to a dev key kept git-ignored in `scripts/setup_testing/.keys/`. `forge-server` and `forge-agent` take an optional compile-time `FORGE_BUILD_VERSION` (`<Cargo version>-dev.<yyyyMMdd.HHmmss>`), ordered after the base version and before the next release.
**Why.** Each local build needs a version newer than the last.
**Notes.** The dev key must never sign real releases. The feed is plain HTTP; integrity comes from the signature.

## D-040 Usernames, and a generated first administrator

**Status.** In force.
**Decision.** Accounts have an optional `username` and `email` (at least one, unique, lowercase) and sign in with either. Installers create the platform administrator `admin` (`--admin-username` / `-AdminUsername`) with a generated 24-character password, printed once and saved to `<data_dir>/initial-admin-password`; Forge deletes the file when that user changes the password. `FORGE_ADMIN_PASSWORD` still sets a chosen password. Users edit their profile with `PATCH /me` and their password with `POST /me/password`, both audited. `/auth/login` accepts `login` and still `email`.
**Why.** `init` validates before creating the database, so a rejected password no longer leaves an installation without an administrator.
**Notes.** Migration 0001 was edited because no release had shipped; older development databases must be recreated, as after D-038.

## D-041 Object storage: managed RustFS and connected S3 services

**Status.** In force.
**Decision.** An object store (issue #1) is `managed`, a RustFS instance Forge installs on a node, or `external`, an existing S3 service connected with an access key. Managed stores have members (node plus exclusive data path) and a slug. Nodes run the new `StorageAction` command with a closed `StoreOp` set. Keys are sealed as vault items and unsealed only into the signed command. S3 calls run from the control plane through the adapter crate `forge-s3` (SigV4 with `ring`, `quick-xml`), at most 8 transfers at a time and 5 GiB per upload. Actions are `storage.manage` (MFA) and `storage.data`.
**Why.** Job payloads hold ids only, and signing with `ring` avoids a second crypto library.
**Notes.** Migration `0002_object_storage.sql`. Older agents need `storage` in `allowed_commands`. Uninstall never deletes data.

## D-042 Object storage high availability with distributed RustFS; no Garage

**Status.** In force.
**Decision.** Managed stores are `standalone` or `distributed`, a RustFS erasure-coded cluster across Linux nodes: at least 2 nodes and 4 drives in total, equal drives per node, at most 32 nodes. Every member gets the identical `RUSTFS_VOLUMES` list (`http://<endpoint_host>:<port><path>` in member order), the same port and credential. Members install in parallel jobs and wait up to 15 minutes for quorum. Status is aggregated (`degraded` while only some run). Garage is dropped from the plan, with the user's approval.
**Why.** RustFS's distributed mode covers high availability, and a second engine would double the install, upgrade and test matrix.
**Notes.** Members carry `data_paths` and `endpoint_host`. An existing Garage service can still be connected as an S3 store.

## D-043 File explorer: one file service, roots, confinement on the node

**Status.** In force.
**Decision.** The HTTP API and SFTP gateway both use `forge-files::FileService`, which resolves root ids, checks Cedar actions, applies the protected-path policy and audits. Operations travel as the signed command `FileAction` (tag 22, allowlist `files`) carrying a `forge_core::files::FileOp` bound to a `RootSpec`; the node checks again. Linux resolves paths with `openat(O_NOFOLLOW)` (`rustix`); container roots use `/proc/<pid>/root`. The `node` root needs `file.node` (`platform_admin` and `workspace_admin` only); other roots are approved with `file.admin` (migration `0003`). `file.write`, `file.delete` and `file.admin` need MFA.
**Why.** No-follow resolution closes the check/use race without `openat2`.
**Notes.** Uploads use 256 KiB chunks. Trash keeps 30 days and 10 GiB per node; 10 revisions are kept for files up to 2 MiB.

## D-044 File transfer over agent heartbeats until a streaming channel exists

**Status.** In force.
**Decision.** File bytes travel inside command results. Reads and upload chunks are at most 256 KiB, base64-encoded, to fit under the 1 MiB heartbeat body limit. The file service calls the agent hub directly, with no job per listing, waiting 30 s for reads and up to 10 minutes for copies, moves and commits. Downloads are pinned to the first chunk's version token, capped at 512 MiB, and sent as `application/octet-stream` attachments with `nosniff` and `Content-Security-Policy: sandbox`. Calls are audited with path and size, never contents or search patterns.
**Why.** No dedicated agent-authenticated streaming channel exists yet.
**Notes.** Transfers are slow and share the agent link with management commands.

## D-045 Remote access through WireGuard access gateways

**Status.** Superseded by D-100: WireGuard remote access was removed; service-scoped port tunnels are the only way in.
**Decision.** Each cluster may name a Linux node as primary access gateway and another as standby. A gateway runs a dedicated WireGuard interface `fgacc<first 6 characters of the cluster id>`, separate from the fabric. Devices register only a public key and get addresses from a per-cluster /24 in `10.250.0.0/16`. Forge-owned nftables tables (`forge_acc_*`) deny by default, with one accept per device and granted destination. Actions are `network.connect` (MFA), `network.access` and `network.manage` (MFA). Each sync renews a 5-minute lease, so a cut-off gateway fails closed.
**Why.** Making devices fabric members would give every device the whole mesh and tie revocation to the fabric's reconcile loop.
**Notes.** A WireGuard config is a bearer credential. The per-cluster lock is in-process, so it does not support several server replicas.

## D-046 Onboarding console, cluster placement at enrollment, cluster handover

**Status.** In force.
**Decision.** Assisted onboarding runs the installer detached (`setsid nohup`) and follows its log every 1.5 s into a bounded in-memory console (`/api/v1/onboarding/console`), with a copy in the job's state. Manual installs report to `POST /api/v1/enroll/progress`, authenticated by their enrollment token until an hour after it expires. Secrets are masked before storage. A node joins its cluster at enrollment; manual tokens record it in `enrollment_targets` (migration 0006). Moving a node between clusters is refused while it is the old cluster's remote-access gateway or ingress edge.
**Why.** Operators see each install command and its output live, and a node is assigned before it is online.
**Notes.** Console lines are lost on a control-plane restart. Progress reporting needs `curl` on the node.

## D-047 Cancel stops the work, not only the job record

**Status.** In force.
**Decision.** Cancelling a job wakes its running step at once through a per-job signal in the engine, and sends the node a signed `CancelAction` (agent protocol tag 25). The agent aborts that background operation; the root helper sees the connection close and kills the recipe's process group. Object store and remote-access commands now run in the background on the agent.
**Why.** A cancel previously took effect only at the next lease renewal.
**Notes.** A cancelled step may leave a half-done change; steps are idempotent, so running the action again repairs it. Agents enrolled earlier need `cancel` in `allowed_commands`.

## D-050 CodeMirror 6 for the file editor instead of Monaco

**Status.** In force.
**Decision.** The console's file editor uses CodeMirror 6 (`@codemirror/*`, MIT) instead of the Monaco editor named in issue #2; the user chose it. It provides syntax highlighting, find and replace, multiple cursors, folding and a side-by-side merge view for save conflicts, in one lazy-loaded chunk bundled with the console. Vim keys and Markdown are left out to keep the dependency set small.
**Why.** The chunk is about 230 KB gzipped, while Monaco would add several MB and web workers for the same use. Air-gapped installs need nothing else.
**Notes.** Formatters are not included. The merge view compares the current file with the user's edit; the original is available from the revisions.

## D-051 Forge-managed SFTP gateway for temporary file access

**Status.** In force.
**Decision.** `forge-file-gateway` is Forge's SFTP server, run inside `forge-server` when `[sftp] enabled = true` (port 2022), built on `russh` and `russh-sftp` 3. It offers only password authentication and the `sftp` subsystem. The user name is the grant id; the password is a 32-byte token shown once and stored as a SHA-256 hash. Grants (migration `0009`) record roots, rights, expiry (at most `max_hours`, default 7 days), client addresses and limits; issuing needs MFA. Every request goes through `FileService` as the grant's creator, and a sweeper closes invalid sessions every 5 s.
**Why.** Effective access is the intersection of the grant, the creator's current roles and the root policy.
**Notes.** Bytes relay over the agent link (D-044). Writes must be sequential.

## D-052 Agent self-update as a signed command with pinned checksums

**Status.** In force.
**Decision.** Agent self-update (issue #4) is an `agent.update` job that sends a signed `AgentUpdate` command (command name `update`) with the target version, download base URL, architecture (`x86_64` or `aarch64`) and the SHA-256 of `forge-agent` and `forge-agent-helper`. The node validates the spec and downloads with `curl` using a fixed argv: `--proto =http,https`, `--max-redirs 0`, a 10-minute limit and a 200 MB cap. A mismatch installs nothing. Every step is authorized as `server.command` (MFA).
**Why.** The checksums are pinned by the control plane's signature and are not fetched beside the binaries.
**Notes.** Nodes need `curl` and a direct route to the control plane.

## D-053 The helper swaps the binaries; the agent confirms after a heartbeat

**Status.** In force. Changed or extended later by D-150.
**Decision.** The root helper performs the update. It stages and verifies the binaries, dry-runs `forge-agent --version`, renames them into `/usr/local/bin/*` keeping `*.prev`, and writes `update-pending.json` in the agent state directory. It restarts both services through `systemd-run --on-active=3`. The new agent confirms after its first good heartbeat, and the helper then removes the marker and the backups. The job's `await` step waits for the node to report the target version.
**Why.** The delayed restart lets the reply reach the control plane before the processes stop.
**Notes.** Self-update needs systemd; Windows agents are updated by reinstalling. Jobs running on the node during the restart can fail and must be re-run.

## D-054 Watchdog rollback on a crash loop or a 5-minute deadline

**Status.** In force. Changed or extended later by D-104 and D-150.
**Decision.** While `update-pending.json` exists, the helper runs a watchdog. It restores the `*.prev` binaries and restarts both services when the new agent has not confirmed within 5 minutes of the swap, or when the helper has started more than `MAX_STARTS` (3) extra times with the marker present. The marker is kept as `update-rolled-back.json` for diagnosis.
**Why.** A bad release cannot strand a node: it returns to the previous version without operator action.
**Notes.** After a rollback the control-plane job fails with a message that says so.

## D-055 Passkeys with an in-house WebAuthn verifier

**Status.** In force. Resolves the question left open in D-006.
**Decision.** `forge-identity` verifies passkeys itself (`webauthn.rs`, `cbor.rs`, `passkeys.rs`) with `ring`. The RP ID is the host of `public_url`. Challenges are 32 random bytes, single-use, stored as a SHA-256 hash with a 5-minute expiry. User verification is always required, so a passkey counts as MFA. Only attestation format `none` and ES256, EdDSA and RS256 are accepted. Recovery is `DELETE /api/v1/users/{id}/passkeys` (`user.manage`, MFA, audited as `auth.passkey.remove_all`) or `forge-server reset-mfa <login>` (`auth.mfa.reset`).
**Why.** `webauthn-rs` needs OpenSSL and Forge allows only `ring` (D-005), so the owner chose an in-house verifier.
**Notes.** Changing the host of `public_url` invalidates every passkey. The verifier and CBOR parser need security review whenever they change.

## D-056 Namespaces live in clusters; projects are removed

**Status.** In force.
**Decision.** The `Project` entity is removed everywhere. New namespaces require `cluster_id` (`POST /api/v1/namespaces`); `PUT /namespaces/{id}/cluster` moves one, with 409 on a name clash. In Cedar a namespace's parent is its workspace (`Namespace in [Workspace]`); the cluster is placement only, so a cluster role does not cover its namespaces. `user.manage` now applies to `Cluster`. Migration 0008 turns `projects` into the internal `namespace_scopes` table with column `scope_id` (the cluster id, or the workspace id while unassigned), and converts project and tenant bindings to namespace bindings.
**Why.** Operators think in clusters, and making the cluster a Cedar parent would have silently widened every existing cluster binding.
**Notes.** Access after the upgrade is equal or narrower. `namespace_scopes` stays until a release can afford a table rebuild.

## D-057 File manager essentials: selection, permissions, archives, previews

**Status.** In force.
**Decision.** Issue #2 step 6 adds bulk copy, move, trash, delete, compress and download as archive (one API call per batch, up to 500 items). Linux `chmod`/`chown` needs `file.admin` (MFA); Windows ACLs are read-only through `icacls`. Archives use `zip` 9 and `tar` 0.4 over `flate2`. Extraction refuses absolute paths, drive letters and `..`, skips links and device files, caps entries (20,000), size (4 GiB) and ratio (200:1), and renames a hidden temporary folder into place at the end. Previews render Markdown, JSON and hex without HTML.
**Why.** Permission changes and extraction go through the same confined no-follow backend and path rules as other file operations.
**Notes.** Compress and extract are one bounded operation of up to 10 minutes. Archive modes and owners are ignored.

## D-058 Compose stacks run Docker's own Compose plugin; YAML parsed on the server only

**Status.** In force.
**Decision.** A stack (issue #7) is a compose document in a namespace, kept as revisions with a sealed `.env` and a folder per node (`/opt/forge/stacks/<ns>/<stack>`). The control plane parses YAML with `serde-saphyr` 2.1.1 (depth 32, 50,000 nodes, 2,000 aliases, 512 KiB), splits the document per node by `x-forge.node`, `x-forge.cluster` or `node.hostname ==`, and sends each part as a JSON tree in a signed `StackAction` (proto tag 31, allowlist `stack`). The root helper writes the compose file itself and runs `docker compose` with a fixed argv. Deploys are `stack.action` jobs, one per node.
**Why.** Compose runs exactly what was checked.
**Notes.** `build:` and cross-node `depends_on` are refused. Migration 0011 adds `stacks`, `stack_revisions` and `stack_nodes`.

## D-059 Stack policy: refuse, or require an MFA-guarded admin permission

**Status.** In force.
**Decision.** Every node part is checked with `forge_catalog::stacks::check` on the server and again in the helper. Host-reaching options (privileged mode, host namespaces, `cap_add`, devices, the Docker socket, binds outside the stack folder and approved writable file roots) need `stack.privileged`, which is admin-only, MFA-guarded and re-authorized at every job step. `build`, `extends`, `include`, `..` or `~` paths and unknown top-level keys are always refused. `stack.manage` covers ordinary stacks. Published ports bind to the node's cluster-network address, else `127.0.0.1`; only `x-forge.public` ports bind to all addresses.
**Why.** A stack using the Docker socket or `/etc` can be saved by an operator but deployed only by an administrator with MFA.
**Notes.** Approved file roots (D-050) double as the bind-mount allowlist.

## D-060 Stack services register as applications; exposure reuses Sites

**Status.** In force.
**Decision.** After a deploy, each service on each node is registered as an application with runtime `compose-service` (spec `{stack, stack_id, service, image, ports}`) and an instance whose state comes from `docker compose ps`. The applications API refuses changes to these with `409`. "Expose via Nginx" creates a Site targeting that application at the node's cluster address. Without a cluster network the target is `127.0.0.1:<port>` and only the service's own node may be the edge. `forge.expose: http|https` marks services for exposure.
**Why.** The stack stays the single source, and stack services appear in services, routing and Sites without new tables.
**Notes.** Applications without instances are deleted.

## D-061 MCP is served by forge-server over Streamable HTTP, with curated tools

**Status.** In force.
**Decision.** Forge serves MCP at `POST /mcp` (issue #6) as stateless, JSON-only Streamable HTTP: one JSON-RPC 2.0 message per `POST`, no batches, SSE or sessions (`GET` and `DELETE` answer `405`). Versions are `2025-06-18`, `2025-03-26` and `2024-11-05`. JSON-RPC is hand-rolled with no MCP SDK. Each tool in the curated catalog `api::mcp::TOOLS` maps to one REST route and is dispatched in process through the `/api/v1` router with an `McpDispatch` request extension. Limits are 64 KiB per result, 1 MiB per request, and 60 calls per minute (burst 20, 4 at once) per connection.
**Why.** The REST handlers, with their Cedar checks, MFA guardrail and audit, are the only path from `/mcp` to data.
**Notes.** Rate limits are in memory per process.

## D-062 Connector identity: dynamic registration, console consent, audience-bound tokens

**Status.** In force.
**Decision.** Connectors use Forge's OAuth 2.1 server: metadata at `/.well-known/oauth-protected-resource[/mcp]`, and anonymous dynamic registration for public clients with strict redirect URIs and a cap (`[mcp] registrations_per_hour`, default 30). `/oauth/authorize` leads to the console consent page (`/connect?request=<id>`, 10 minutes). Approval creates an `agent_connections` row; tokens carry its `connection_id` and are bound to `<public_url>/mcp`. `auth.rs` refuses a connector token without the `McpDispatch` marker, and `/mcp` refuses API keys, app tokens and browser sessions. Migration 0013 adds `oauth_clients` and `agent_connections`.
**Why.** A leaked connector token cannot drive the REST API, and registration grants nothing without a person's approval.
**Notes.** The `[mcp]` section is off by default.

## D-063 Agent modes are enforced on the server; agents never hold MFA

**Status.** In force. Changed or extended later by D-073.
**Decision.** Each connection has a mode chosen on the consent page and checked on every call: `read_only` (default) or `auto` (also reversible writes within the person's permissions). `[mcp] max_mode` caps it server-wide. Destructive tools (`forge_deploy_stack`) and tools under the MFA guardrail are never listed or run. `auth.rs` clears the MFA flag on every connector request, even with `dev_skip_mfa`. Audit events keep the person as actor and add `via`. File tools refuse the whole-node root.
**Why.** Client-side permission settings are not the boundary, and node keys and secrets must never reach a model provider.
**Notes.** The Ask mode is deferred to issue #5; until then such actions are refused, not queued.

## D-064 MFA is the operator's choice per installation; self-hosted login challenge

**Status.** In force. Supersedes D-026. Changed or extended later by D-097, D-134 and D-285.
**Decision.** `[security] require_mfa` (default `true`, env `FORGE_REQUIRE_MFA`) sets whether MFA-guarded actions need MFA. The installer takes `--mfa required|off`, and `forge-server mfa status|on|off` edits `forge.toml`; a restart applies it. With MFA off, browser sessions and API keys count as MFA-verified, but connector sessions never do (D-063). Changes are audited as `config.mfa`. `dev_skip_mfa` is a deprecated alias of `require_mfa = false`. Password sign-in also needs a proof-of-work challenge (`[security] login_challenge`, default `true`, `GET /auth/challenge`) of 17 bits, plus up to 7 for recent failures.
**Why.** Installations differ in risk, so the operator decides and the choice is visible and audited. The challenge slows password guessing without a third-party CAPTCHA.
**Notes.** Passkeys, SSO and API keys need no challenge.

## D-065 Custom Nginx blocks use a directive allowlist and need server.command

**Status.** In force.
**Decision.** Site and proxy-profile custom blocks are parsed with an Nginx-style tokenizer, and every directive must be on a fixed allowlist in `forge_catalog::sites`. Directives that take a file path, change the Nginx process or load code (such as `root`, `alias`, `*_log`, `include`, `load_module`) and Unix sockets are refused. Saving or applying a non-empty block also needs `server.command` (MFA) on every edge, checked by the API and again by the job runner.
**Why.** A substring denylist let `access_log` write into `/etc/cron.d` as root; an allowlist closes that whole class.
**Notes.** Saved blocks with other directives fail on their next apply. Let's Encrypt renewals of such a site need `server.command` of the last applier.

## D-066 Uploaded certificate keys need certificate.use and go only to the site's edges

**Status.** In force.
**Decision.** A new Cedar action `certificate.use` (platform and workspace admins, MFA guardrail, on `Workspace` and `Server`) is required to deploy an uploaded certificate's private key. The sites flow checks it on the workspace. A site apply with `tls: uploaded` requires it on each edge in the job runner, and the key is unsealed only for jobs the sites flow created for the site's current edges. `POST /servers/{id}/commands` refuses `tls: "uploaded"`.
**Why.** `proxy.manage` on one node must not be enough to pull a workspace's wildcard key onto that node.
**Notes.** Operators can still deploy Let's Encrypt sites, but not uploaded certificates.

## D-067 The forge CLI ships in every release as raw binaries per target

**Status.** In force.
**Decision.** Each release publishes the `forge` CLI (crate `forge-cli`) as raw binaries named `forge-cli-<rust target>[.exe]`: `forge-cli-x86_64-unknown-linux-musl`, `forge-cli-aarch64-unknown-linux-musl`, `forge-cli-x86_64-pc-windows-msvc.exe`, `forge-cli-aarch64-apple-darwin` and `forge-cli-x86_64-apple-darwin`. The two macOS binaries are built in one job on `macos-14`; there is no universal file. Every binary is listed in the signed `SHA256SUMS`. The CLI is built in its own `cargo build` after the server and agents, so its features (the `zbus` blocking API) do not change those binaries. TLS stays rustls with `ring`.
**Why.** The CLI follows the asset pattern of `forge-server-*` and `forge-plugin-runner-*`.
**Notes.** The names are a public contract and never start with `forge-agent-`, because the self-updater copies every such asset to the server's agent downloads. macOS binaries need macOS 11 or later and are not code-signed or notarised yet.

## D-068 The root helper verifies Forge's signature itself

**Status.** In force.
**Decision.** The agent forwards each privileged command to `forge-agent-helper` exactly as Forge signed it (`{"op":"signed"}`). The helper checks the Ed25519 signature against Forge's command key and the target against this node's id, both pinned in `/var/lib/forge-agent-helper/pin.json`, checks lifetime and clock skew, refuses replays, and derives the request with `HelperRequest::from_command`. Once a pin exists, unsigned privileged requests are refused. The exceptions are the agent's confirmation after a self-update and two read-only lookups: login accounts (D-078) and `container_state` (D-085), which accepts only `forge-app-*` names and returns only `{id, running, status, health}`. The installer pins as root after enrollment (`forge-agent-helper pin`); older nodes pin on first use from the agent's `identity.json`.
**Why.** Code running as the `forge-agent` user can no longer act as root. It can only pass on what Forge signed for this node.
**Notes.** Admitted operation ids are appended to `seen.log` without fsync and compacted into `seen.json` every 1024 ids, keeping the newest 4096; a log over 16 MiB is read from its last 16 MiB. First-use pinning does not protect a node whose agent user was already compromised; revoke the node and onboard it again. Windows agents are not covered.

## D-069 Browser terminal certificates are bound to one node

**Status.** In force.
**Decision.** Forge signs terminal certificates whose only principal is `forge.<server_id>.<login>` for nodes that report node-bound certificates in their facts (`ssh_principals`), and the bare login for nodes that do not yet. On a Linux node with the browser terminal enabled, the root helper writes the node's id (from its pin, D-068) to `/etc/ssh/forge_node_id`, adds `AuthorizedPrincipalsCommand /usr/local/bin/forge-agent-helper ssh-principals %u` (run as `nobody`) to Forge's block of the sshd configuration, checks it with `sshd -t` and reloads sshd.
**Why.** A certificate for one node is refused on every other node, so a redirected terminal or a stolen certificate works nowhere else.
**Notes.** `AuthorizedPrincipalsCommand` applies to every user CA sshd trusts on that node, so certificates from an operator's own CA are refused afterwards. Windows nodes keep bare-login certificates.

## D-070 Command kinds an operator removed stay removed

**Status.** In force.
**Decision.** `agent.toml` records in `offered_commands` which command kinds an install or update has already offered. The node installer calls `forge-agent offer-commands`, which adds only kinds this release offers for the first time. A kind that was offered and is missing from `allowed_commands` was removed by the operator and stays removed. The agent runs the same step at every start, so self-updated nodes get new kinds too. The installer no longer edits `agent.toml` with `sed`. Enrollment records the full list as offered.
**Why.** Restricting a node by editing `allowed_commands` must survive updates.
**Notes.** A config written before this tracking cannot tell a removal from a kind never offered, so the first update adds every missing kind once and operators must remove them again.

## D-071 Canary rollouts are a durable parent job over ordinary agent updates

**Status.** In force. Changed or extended later by D-148.
**Decision.** `POST /agents/rollouts` starts an `agent.rollout` job with one step, `roll`. It splits nodes into batches of 1 to 100, the first being the canary, submits an ordinary `agent.update` job per node, and starts the next batch only when every node is on the target version. The first failed or refused node, or a batch over 30 minutes, stops the rollout. Child idempotency keys are `agent.update:<node>:<version>:<rollout>`. `server.command` (MFA) is checked for every node before queuing. Automatic updates (`agents.auto_update`) are off by default; when on, the server checks every 5 minutes and, inside a weekly UTC window, starts one rollout per new version as the person who enabled them (`enabled_by`). The generic settings editor refuses `agents.*` keys.
**Why.** Rollouts reuse the tested single-update path, and acting as a named person keeps automatic rollouts inside Cedar and the audit trail.
**Notes.** A rollout needs `[jobs] concurrency` of at least 2. Rollouts and the setting are platform-scoped (`system.update`); one rollout runs at a time under a process-wide lock. The enabling person must still exist, be enabled and have saved the setting with MFA within the last 90 days.

## D-072 CLI device sign-in (RFC 8628) and step-up for bearer sessions (RFC 9470)

**Status.** In force.
**Decision.** `forge auth login --device` uses the OAuth device grant. `POST /oauth/device_authorization` accepts only the first-party client `forge-app`. Pending requests live in memory for 10 minutes, the device code is stored only as a hash, and the user code is 8 letters (`XXXX-XXXX`) from `BCDFGHJKMNPQRSTVWXZ`. Only a person's console session with its CSRF token can approve or deny; wrong codes are limited to 10 per person per 15 minutes. `step_up_required` answers carry `WWW-Authenticate: Bearer error="insufficient_user_authentication"` but keep status `403`. `POST /auth/step-up` with a bearer session returns a new token pair with MFA and revokes the old session. Connector (MCP) sessions can never step up.
**Why.** Headless machines sign in without copying passwords or long-lived keys, and approval stays tied to a signed-in person.
**Notes.** After security review, device tokens never carry MFA, whatever the approving session had; the CLI steps up when needed (`forge auth step-up`). Each address may hold at most five pending requests (loopback excepted). A control plane restart drops pending requests.

## D-073 Ask mode: agent changes become approvals that run as the approving person

**Status.** In force. Supersedes the part of D-063 that refused destructive and MFA-guarded tools in every mode.
**Decision.** Connections get a third mode, `ask`, between `read_only` and `auto`; it is the consent page's default, capped by `[mcp] max_mode`. In `ask` every change becomes a pending approval. In `auto` reversible changes run, and destructive and MFA-guarded tools become pending approvals. Approvals live in the generic `approvals` table (migration 0014) with a `kind` column; `mcp.tool` is the first kind. The call answers `{approval_id, status: "pending", url, expires_at}`, and `forge_approval_status` reads the outcome. Only the connection's owner decides, from a console session with CSRF. Approving replays the stored REST request once through the `/api/v1` router with the approver's session. Audit actions are `mcp.approval.request` and `mcp.approval.decide`.
**Why.** An agent can propose any change the person could make but cannot approve one, so MFA stays with people.
**Notes.** Approvals expire after 15 minutes and at most 10 wait per connection. Destructive tools need an MFA-verified approver. Revoking a connection or client cancels its pending approvals. There are no notifications yet.

## D-074 Idempotency-Key on mutations: stored, sealed outcomes per person

**Status.** In force.
**Decision.** A middleware in front of every `/api/v1` handler honours the `Idempotency-Key` header (1 to 255 visible ASCII characters) on `POST`, `PUT`, `PATCH` and `DELETE`. The key is scoped to the principal and the kind of credential. The fingerprint is SHA-256 over method, path with query, and body. The first request claims a pending row in `idempotency_keys` (migration 0015). A 2xx answer with JSON or an empty body of at most 256 KiB is stored, with the body sealed by the vault envelope, and replayed with `Idempotent-Replayed: true`. A retry while running gets `409 idempotency_in_progress` with `Retry-After: 1`; the same key with a different request gets `422 idempotency_key_reused`. Any other outcome releases the key. The CLI sends a random key with every mutation; `forge api call|request --idempotency-key` sets it.
**Why.** Scripts and the CLI can retry after a lost answer without creating a second API key or starting a second deploy.
**Notes.** Keys expire after 24 hours, a pending row older than 10 minutes is freed, and each person and credential kind holds at most 1,000 keys. Secret-bearing paths are never stored. Replays are audited only as `idempotency.replay`. Connectors get no idempotency.

## D-075 CLI terminal and exec through the SSH broker, with a revocable session registry

**Status.** In force.
**Decision.** `forge nodes terminal` and `forge nodes exec` use the console terminal's SSH broker: the server checks `terminal.open` (MFA), signs a five-minute node-bound certificate (D-069) and relays bytes. The CLI connects to the existing WebSocket route and a new `GET /servers/{id}/exec` route with its bearer token in the `Authorization` header. A request with both a bearer token and a session cookie is refused. Exec streams through the new `RemoteSession::exec_stream` port (`ExecEvent`); the command line is audited as `terminal.exec` (first 1,000 characters). An in-process registry lists sessions (`GET /terminal-sessions`), and the owner or anyone with `user.manage` can end one (`POST /terminal-sessions/{id}/revoke`, audited as `terminal.revoke`). The CLI adds `tokio-tungstenite` and `crossterm`.
**Why.** Shell access from scripts and AI agents goes through the same authorization, MFA, certificates and audit as the console, never through stored SSH keys.
**Notes.** Bearer sessions keep the 12-hour cap and one-minute recheck. The registry lives in one server process, so a multi-instance control plane would need a shared one. Secrets in arguments land in the audit log; use stdin.

## D-076 `forge update`: signed self-update of the CLI, verified like the server's

**Status.** In force.
**Decision.** `forge update` reads the same release feed as the server's self-update (D-037). It downloads `SHA256SUMS` and `SHA256SUMS.sig`, checks the Ed25519 signature with the release key compiled into the CLI, then downloads `forge-cli-<target>` and checks its hash. The verification code lives in `forge_sdk::release`, which the server's updater re-exports. The CLI writes the new binary next to itself, runs it once (`--version` must print the release's version) and swaps it in by renaming; the old binary stays as `forge.prev`. Feeds and downloads must use HTTPS (loopback HTTP for tests), and no credentials are sent. An older release needs `--allow-downgrade`. `FORGE_UPDATE_FEED` and `FORGE_UPDATE_PUBLIC_KEY` serve mirrors and test feeds.
**Why.** A hand-installed CLI stays current, and a tampered or non-starting download leaves the installed binary untouched.
**Notes.** The CLI's version comes from `FORGE_BUILD_VERSION`; builds without it report the crate version and compare as older than any dated release. Package-manager installs should update through their manager.

## D-077 Typed OpenAPI schemas from the handlers' own types; schemars stays in the server

**Status.** In force.
**Decision.** The route scanner (`build_routes.rs`) records each handler's `Json<T>` body, `Query<T>` and `Json<T>` answer. When `T` derives `JsonSchema`, the generated `route_schemas()` asks `schemars` for its schema, and `/api/openapi.json` lists it under `components/schemas` and marks each operation `typed`, `partial` or `untyped`. `schemars` is a dependency of forge-server only. Types from other crates are described through `#[schemars(with = …)]` or mirrors in `api/schema_types.rs`, which fail to compile when the real type changes. A gate test fails when a JSON request body has no schema; its allow list holds only `POST /sites/preview` and `PUT /clusters/{id}/profile`. The CLI validates bodies against the server's schema before sending (`--no-validate` skips it); `forge api describe` prints the schemas.
**Why.** forge-core and forge-catalog are shared with forge-agent and built in the same cargo run, so a schemars feature there would reach the agent's build.
**Notes.** No client is generated. Most answers are still `Json<Value>` and stay untyped.

## D-078 Terminal accounts: discovered by the helper, created as root, saved on enroll

**Status.** In force.
**Decision.** Nodes report terminal accounts in their facts (`login_accounts`): `root` when `sshd -T` allows root logins with keys, and usable local users with uid ≥ 1000 (not `65534` or `forge-agent`). The helper's `login_accounts` request is read-only and allowed unsigned. `GET /servers/{id}/logins` returns `saved` and `discovered`. Accounts are created only by the installer as root (`forge-agent-helper terminal-account <name> [--sudo]`) or by the signed command kind `terminal_account` (`POST /servers/{id}/terminal-account`, `server.command` with MFA, Linux only, audited as `server.terminal_account.create`). The account gets the password `*`. Passwordless sudo is written only when asked, to `/etc/sudoers.d/forge-<name>`, checked with `visudo -c`. Names follow `[a-z_][a-z0-9_-]{0,31}`. The agent reports the account at enroll (`EnrollRequest.terminal_account`).
**Why.** Operators get a working login on every new node without passwords, and the picker shows what each node really has.
**Notes.** The console defaults to creating `forge-ops` without sudo; the API creates none unless asked. Forge never deletes accounts. Windows nodes report and create none.

## D-079 Windows nodes: install.ps1 and a ForgeAgent service, LocalSystem for now

**Status.** In force.
**Decision.** The server serves `forge-agent-windows-x86_64.exe` at `/agent/download/windows/x86_64/forge-agent` and a PowerShell installer at `GET /install.ps1`, rendered with the server URL, agent URL and agent SHA-256, never the token.

- The script is PowerShell 5.1 compatible and requires Administrator and 64-bit Windows 10 1809 / Server 2019 or later. It downloads over HTTPS (HTTP only with `FORGE_ALLOW_HTTP`), verifies the hash, installs to `C:\Program Files\OrbynForge`, restricts `C:\ProgramData\OrbynForge` to SYSTEM and Administrators, enrolls with `$env:FORGE_ENROLL_TOKEN` and runs `forge-agent service install`. `-Uninstall [-Purge]` removes it.
- The agent gains `forge-agent service install|uninstall|run` on the `windows-service` crate. The `ForgeAgent` service runs as LocalSystem, restarts after 5 s, 10 s and 60 s, logs to `<state>\logs\forge-agent.log`, and a stop is bounded at 15 s.
- Hardening: the download goes to `C:\Program Files\OrbynForge\forge-agent.exe.download`, never `%TEMP%`; the data folder ACL is set with `Set-Acl`; `service install` refuses a binary outside `%ProgramFiles%`.

**Why.** Windows nodes are installed, verified and kept running like Linux nodes. The owner accepted LocalSystem because a split agent would add a service and named-pipe protocol without removing the need for LocalSystem.
**Notes.** A compromised agent process is SYSTEM on that node. Self-update and rollouts skip Windows nodes, and assisted (SSH) onboarding stays Linux only. Workloads run under an operator-chosen account (D-081).

## D-080 Process actions on Linux and Windows nodes, without new unsafe code

**Status.** In force.
**Decision.** A new Cedar action `process.manage` (platform admin, workspace admin, operator; MFA guardrail) gates `POST /servers/{id}/processes/{pid}/signal` and `…/priority`, audited as `server.process.signal` and `server.process.priority`. They travel as the signed command `ProcessAction` (tag 33, allow-list kind `process_action`). The request names the process's start time, and the node refuses a reused PID and protected processes (PID 0, `forge`, `forge-*`, init and kernel threads, Windows system processes). On Linux the root helper sends `term`, `kill`, `hup` or `int` through a pidfd and sets `nice` (-20 to 19) with `setpriority`, via rustix. On Windows the agent runs `%SystemRoot%\System32\taskkill.exe` and the built-in PowerShell for priority classes (`idle` to `high`, never `realtime`).
**Why.** Operators need to end or deprioritise a runaway process with the same authorization, MFA and audit as other root-equivalent actions, and the owner chose no new `unsafe`.
**Notes.** On Windows a PID could be reused in the milliseconds between the start-time check and `taskkill`. The listing reports `load: null` there, and domain account owners show as SIDs.

## D-081 Each native app runs as its own readable account (Linux); Windows workload accounts planned

**Status.** In force.
**Decision.** A native app's account is `<namespace>-<app>`. When that exceeds 32 characters, or a foreign account already has it, Forge uses the name shortened to 25 characters plus a 6-hex hash. The GECOS comment `Orbyn Forge app <ns>/<app>` marks the account; the agent adopts an existing account only with exactly that mark. Accounts are looked up with `getent` and managed with `useradd`, `usermod` and `groupmod`. The home stays `/srv/forge/apps/<ns>/<app>` (0750); the env file is `root:<account>` 0640 in a 0711 namespace folder. An older `fa-<app22>-<hash>` account is renamed on the next deploy with `usermod --login`, keeping its uid. This is `run_as: dedicated`.
**Why.** An app's processes, files and audit entries carry its name, and its files can be confined to it.
**Notes.** Other accounts and the Windows side are designed but not built. Removing an app keeps its account and files. A stray process under the old account makes the rename fail.

## D-082 Plain deploy stays without MFA; container mounts outside the app folder need stack.privileged

**Status.** In force.
**Decision.** `deploy` stays outside the MFA guardrail. A plain deploy may mount only the app's folder `/srv/forge/apps/<ns>/<app>/` and the node's approved file roots; any other host path needs `stack.privileged` (MFA). The API checks each node before any job starts and puts the mounts in the job payload (`privileged_mounts`). The job re-authorizes `stack.privileged` at every step and refuses a mount that is not in the payload. Docker sockets, system paths and Forge's folders stay refused for everyone.
**Why.** API keys and connector sessions never count as MFA-verified (D-063, D-064), so guarding `deploy` would end CI and connector deploys. Arbitrary host mounts had given a Developer or an API key root on the node without MFA.
**Notes.** Existing containers keep running; redeploying one with such a mount needs an administrator with MFA.

## D-083 File access on a native app's folder runs as the app's account (Linux)

**Status.** In force.
**Decision.** An approved root that is exactly `/srv/forge/apps/<ns>/<app>` is a `RootSpec::App { namespace, app }`; earlier roots are converted on use. A directory that holds app folders, or lies inside one, is refused by the control plane and the node.

- The root helper resolves the app's account itself (D-081), refuses owner changes, the `.forge` folder and moving or removing the folder, strips setuid and setgid, and starts `forge-agent-helper file-worker` with the app's uid and gid, a cleared environment and cwd `/`.
- The worker verifies its ids in `/proc/self/status`, lowers limits with `setrlimit` (512 files, 2 GiB file size) and runs the unchanged file engine.
- Trash and revisions go to `/var/lib/forge-app-store/<ns>/<app>` (0700).
- The helper treats the worker as untrusted: strict answer schema, 48 MiB cap, 120 s timeout (600 s for search), at most 8 workers per node.
- The worker confines itself with Landlock (`landlock` 0.4.7, Linux-only in `forge-agent`) to the folder and store, and reports `full`, `partial`, `none` or `error: <reason>`, audited as `confined_reported`.

**Why.** The kernel enforces the boundary, so a bug in Forge's path checks reaches no more than the app's account could.
**Notes.** Landlock is best effort and fails open on `error`, so containers keep working. Files root created earlier stay read-only in the explorer. The hardening guide recommends `kernel.yama.ptrace_scope` 1. Audit events add `app` and `as_reported`.

## D-084 Fleet-wide local names in every node's hosts file

**Status.** In force. Changed or extended later by D-116.
**Decision.** Every enrolled node keeps its workspace's node and service names in a marked hosts-file block (`# BEGIN orbyn-forge names` … `# END orbyn-forge names`), also in its Forge containers' hosts files.

- Names use `[names] suffix` (default `local`): `<node>.<cluster>.local` and `<app>.<ns>.<cluster>.local` in a cluster, `<node>.local` and `<app>.<ns>.local` outside one.
- A label is set by a user (`PUT /servers/{id}/dns-name`, Cedar `server.rename`, audited `server.dns_rename`) or derived once. Labels are stored in `node_names` (migration 0017, unique per workspace) and never move on their own; a taken label is refused with `409`.
- The server rebuilds lists every 30 s and sends a signed `names` command (tag 34, `system:names`) on change, on reconnect and every 10 minutes. Addresses are the mesh address within one fabric, otherwise the address the server sees the agent connect from.
- The node rechecks labels and the suffix (`check_suffix`), changes only the marked block, and rewrites in place under a lock with `O_NOFOLLOW` and fsync. Files over 16 MiB (4 MiB for a container) are refused.
- `GET /names`, `forge dns list` and the console show ports.

**Why.** In-place writes are needed because hosts files are bind-mounted into containers, where an atomic rename would leave stale copies.
**Notes.** The write is not atomic: a crash can leave a hosts file empty or partial. `.local` is also the mDNS domain, so operators may set the suffix to `internal`, `lan`, `home.arpa` or an owned domain. Existing fabrics keep `<slug>.forge.internal`.

## D-085 Observations: one shared record of health evidence, with an ordered transition feed

**Status.** In force. Changed or extended later by D-105.
**Decision.** `forge_core::observation` defines the vocabulary (`ObservationKey`, `Subject`, `HealthState`, `StartupState`, `generation`) and the pure rules `decide`, `stale_transition` and `clamp_observed_at`. Four ports split access: `ObservationStore`, `ObservationQuery`, `TransitionFeed` (ordered by a `seq` cursor) and `ObservationRetention`. The `forge-health` service (`ObservationRecorder`) owns validation and write policy.

- A node may report only `server:<itself>` and `application:<id>` for apps placed on it (`InstancePlacements` port).
- Freshness uses the server clock: `fresh_until = received_at + fresh_for_ms`, clamped to 1 s to 1 h. Stale reads as `unknown`, which is not evidence. Executor times more than 30 s off are clamped and flagged `skewed`.
- The current value is rewritten only on change or when freshness falls below half. History gets a row per change plus a keep-alive every 5 minutes, kept 7 days.
- Transitions are an outbox in the same transaction, with `seq` as `MAX(seq) + 1` and a unique dedupe key. Retention keeps the newest 100,000.
- New action `health.view`, for every role with `view`, on `Platform`, `Workspace`, `Namespace`, `Cluster`, `Server` and the new `Application` entity. Observations are not audited.

**Why.** Alerts, automation, observability and database probes need one shared record, so one failure does not trigger several copies of the same action.
**Notes.** The transition feed has no workspace column, so every consumer must authorize or filter each transition itself. Missing and hidden resources both answer `403`.

## D-086 Access profiles and service accounts (issue #13, phase 1)

**Status.** In force. Changed or extended later by D-097.
**Decision.**

- An access profile is a named list of actions. Each change publishes an immutable revision that becomes a Cedar template built in JSON form from typed `Action` values; an assignment links it with the user and a scope (workspace, cluster, namespace, server, application). No user text reaches policy text.
- Built-in profiles are generated from `Schema::action_entities` and are read-only. Custom profiles never gain later actions.
- Assigning needs `user.manage` on the scope, MFA, and every action of the profile; publishing runs the same check on every assigned scope. Managing profiles and service accounts is the new `access.manage` action. Expiry is checked at every decision; a sweeper runs every 30 seconds.
- Service accounts are users with `kind = 'service'`: tokens only (90-day default expiry, at most 10 per account, 20 issued per hour), never MFA or interactive sign-in. Migration 0019.
- Health policies: one typed `forge_catalog::health::HealthPolicy` stored in the spec as `health`, with `GET`/`PUT /applications/{id}/health`. Exec and shell checks run only as the app's account (D-081, D-083) and need `health.command` (MFA); other changes need `health.configure`. `default_checks` gives a liveness check with a 10 s period and 3 failures.
- `ObservedValue` gains `Measure { milli: Option<i64>, unit: Unit }` (D-087); subjects `node.cpu.percent`, `node.mem.used_percent`, `node.disk.used_percent`.
- The agent runs read-only checks and reports on `Heartbeat.health` (field 8, at most 256 per beat). `ObservationRecorder::expire_node` writes `unknown` with `node_offline`.

**Why.** Seven fixed roles cannot express narrow grants, and background work needs an identity that is not a person.
**Notes.** Scopes sit inside the one workspace (D-016). Measure-to-measure changes are not feed transitions. Configured HTTP/TCP checks are in D-105.

## D-087 Alerts: a reusable rule engine, durable alarm episodes, evaluation separate from notification

**Status.** In force. Changed or extended later by D-110.
**Decision.**

- The `forge-rules` crate does pure evaluation with no Forge types and no clock. A `RuleSpec` has a trigger condition, a mode (immediate, sustained, window average, repeated breaches, any in window) and a recovery. A `Tracker` per series refuses late or duplicate samples and samples more than 30 s in the future. Unknown interrupts a pending condition or recovery but never resolves a firing alarm. Trackers serialize.
- `forge_core::alerts` holds rules, alarm episodes and the ports `AlertRepository` and `AlertStateRepository` (migration 0020). A partial unique index (`fingerprint WHERE state = 'firing'`) gives one active episode per series.
- The `forge-alerts` evaluator runs every 15 s, reads evidence from a `SeriesSource` and resolves workspaces through `ResourceResolver::resolve_many`, as D-085 requires. The first source is `node.agent.status`; numeric measures are read through `ObservationQuery::latest`.
- Evaluation never sends anything; notifications will read alarm transitions through an outbox.
- `alert.view` (all roles but customer) and `alert.manage` (platform and workspace admins, operators) apply on the workspace. A hidden alarm answers `404`.

**Why.** Automation event rules and node alarms need the same rule evaluation, and timing rules need a timer because time passes without a transition.
**Notes.** An alarm ends without recovery when its rule is deleted, disabled or changed, or its resource is deleted. Rule changes, acknowledgements and notes are audited; evaluator passes are not.

## D-091 Port tunnels: a relay through the control plane, dialled back by the node

**Status.** In force. The port allow-list part was amended by D-100.
**Decision.** Every TCP connection is relayed through the control plane, and the node dials back.

- `forge tunnel open -n <node> -p <port>` listens locally; `POST /api/v1/tunnels` checks `network.tunnel` (new Cedar action, MFA guardrail; operators and admins). The CLI holds a control WebSocket (`/tunnels/{id}/control`); an unclaimed tunnel is dropped after 30 s.
- Each local connection opens `/tunnels/{id}/connect`. The server signs a `TunnelOpen` (proto tag 38) with a single-use 32-byte stream token, stored only as a hash.
- The agent dials only `127.0.0.1:<port>` or `[::1]:<port>`, then posts a streaming mTLS HTTP/2 request to `/agent/v1/tunnel/<id>`. Bytes travel raw, with bounded channels of 8 frames of 64 KiB.
- `[tunnels]` defaults: 8 tunnels per user, 32 connections per node, 256 per server, 15 minutes idle, 12 hours of lifetime. The control socket rechecks the owner's sign-in and `network.tunnel` every 15 s. `DELETE /tunnels/{id}` closes every leg.

**Why.** Nodes behind NAT must be reachable, which SSH from the server cannot do, and chunked transfers over the command channel would be slow.
**Notes.** D-100 removed the hand-typed allow-list and `PUT /tunnel-ports`: a tunnel names a service from the service port catalogue, with a default lifetime of 8 hours, at most 7 days, and `never` only behind `[tunnels] allow_never_expiry`. Only people may tunnel; connector sessions are refused. A non-loopback `--bind` needs `--allow-remote-bind`. Services that trust loopback are open to anyone allowed to tunnel to their port.

## D-092 Remote access redesign: reachable gateway addresses, real network addresses, generated keys

**Status.** Superseded by D-100, which removed WireGuard remote access.
**Decision.** This entry redesigned WireGuard remote access (D-045) before it was removed.

- A gateway had 1 to 8 reachable addresses (`GatewayAddress { endpoint, label, interface }`), checked by `valid_device_endpoint`; a profile stored its choice in `access_profiles.endpoint` (migration 0030).
- Each cluster gateway setup had an addressing mode: `real` (the node's observed address on a network the gateway shares, checked by `real_destination`) or `cluster` (the fabric `/32`).
- Tunnels were split only; `client_config` never wrote a route shorter than `/8`.
- Private keys were generated on the client (browser WebCrypto, or the CLI's `--generate-key`), so the server received only the public key.
- Never expiry needed `[remote_access] allow_never_expiry = true` and `network.manage`, and was stored as `NEVER_EXPIRES` (9999-12-31).
- `forge remote-access gateway-set|gateway-off|addresses` gave CLI parity.

**Why.** Generated profiles were unusable as issued: the endpoint was an unresolvable host name, the address was a mesh address and the private key was a placeholder.
**Notes.** What survives after D-100: agents still report `interfaces` in their facts, and `NEVER_EXPIRES` moved to `forge_core::clock`, shared by SFTP grants, tunnels and tunnel grants.

## D-093 Object stores: the node is the failure unit; data deletion needs an ownership marker

**Status.** In force.
**Decision.** Drives of one node may share a device; the recipe warns per shared drive and sets `RUSTFS_UNSAFE_BYPASS_DISK_CHECK=true` only for that member. Every data path carries a `.forge-objstore` marker with the store id, written only into an empty directory or one holding RustFS data. Delete-data removes a path only when the marker matches, neither the path nor its parents are symlinks or reparse points, and it does not overlap or contain another store's data; otherwise it is skipped and logged.
**Why.** RustFS refuses drives on a shared disk by default, and data paths are free-form directories that could name unrelated data.
**Notes.** Older agents reject the new `owner` and `delete_data` fields: the job resends other operations without `owner`, and a delete fails asking for an agent update.

## D-094 Migrations squashed into one initial migration before the first release

**Status.** In force.
**Decision.** The 20 migrations up to `0031_file_grant_owner.sql` are squashed into `0001_initial.sql`, which runs their SQL in the original order. The originals stay in git history. From here on a migration that a published build contains is never edited or squashed; changes go into a new file, starting with `0002_…`.
**Why.** No install had to be upgraded across them: the only published build was the unused `v0.1.0-rc-01` pre-release. One file is easier to review.
**Notes.** A database created by an earlier build, including `v0.1.0-rc-01`, cannot be upgraded and must be reinstalled.

## D-095 Native apps are prepared on placement and get an automatic app root

**Status.** In force.
**Decision.** A new app action `prepare` (`forge_catalog::apps::APP_ACTIONS`) creates only the app's account, folder and file-explorer store. Placing a native app on a new Linux node submits an `app.action` `prepare` job, authorized as part of `deploy`. After a successful `prepare` or `deploy` the job approves a writable `application` root (`RootSpec::App`, D-083) unless one exists on that folder; removal deletes it. Both are audited as `file.root.create` and `file.root.delete` with `automatic: true`. `FileService::add_root` refuses a second root of the same kind on a folder with `409`.
**Why.** The folder and account existed only after the first deploy, so code could not be uploaded first, and the root had to be approved by hand per node.
**Notes.** A hand-approved root is kept as it is. Earlier exact duplicates are hidden from the list (oldest kept), not deleted.

## D-096 Readable CLI output: colour, key/value views, YAML/XML, paging (MOP E-01–E-04)

**Status.** In force.
**Decision.** `forge` never prints raw JSON as its default human output. `--output table` renders objects as key/value views and lists as tables. `-o json` is pretty on a terminal and compact when piped; `-o yaml` and `-o xml` print the same `forge.cli/v1` envelope from hand-written serializers in `forge-cli/src/out.rs`. Colour appears only on a terminal (`--color auto|always|never`, `NO_COLOR`). Long output pages through `$FORGE_PAGER`, `$PAGER` or `less`, or a built-in pager on Windows. List commands take `--limit/--page/--all`.
**Why.** Human output should be readable without adding a YAML or XML crate.
**Notes.** The test `queryparity.rs` fails when an API query parameter has no matching flag or `query` mapping in `parity.json`. `time`'s `local-offset` feature is enabled.

## D-097 Elevated tokens: per-token MFA powers for automation (amends D-021, D-064, D-086)

**Status.** In force. Amends D-021, D-064 and D-086.
**Decision.** API keys and service-account tokens get an `elevated` flag (`api_keys.elevated`, migration `0002_token_elevated.sql`, default 0). Where MFA is required, an elevated token counts as MFA-verified: `mfa = !mfa_required || (elevated && allow_elevated_tokens)`. Creating one needs an MFA-verified session and `[security] allow_elevated_tokens` (default `true`; `forge-server elevated-tokens on|off`, `FORGE_ALLOW_ELEVATED_TOKENS`). With the policy off, creation is refused with `elevated_tokens_disabled` and existing elevated tokens act as normal ones.
**Why.** With MFA required, no token could run guarded actions, so the CLI was unusable in CI.
**Notes.** `factor_verified` stays false, and audited token calls record `token_id` and `elevated`. Connector (MCP) tokens never hold MFA (D-063).

## D-098 Version choice for self-update, upgrades only, agents follow, migration guard (amends D-037)

**Status.** In force. Amends D-037. Changed or extended later by D-146 and D-147.
**Decision.** `GET /system/update/releases` lists releases newer than or equal to the running version, from `[update] releases_url` or `feed_url` minus `/latest`. `POST /system/update/apply {version, agents, batch}` installs any listed version strictly newer than the running one, never a downgrade. The agent follow-up (`rollout` by default) is stored in `applied.json`; once agents have reconnected to the new server, it submits one `agent.rollout` (D-071) as the applier, audited as `system.update.agents`. The dry run also runs the new binary's `check-migrations`.
**Why.** Operators want to stage upgrades and keep agents in step with the server. Migrations only move forward, so downgrades are refused.
**Notes.** `check-migrations` exits non-zero when the database has applied migrations the binary does not know.

## D-099 `forge-server enroll-token`: local enrollment for the installer

**Status.** In force.
**Decision.** `forge-server enroll-token --cluster <name> --hostname <h> --ttl-minutes <n>` runs on the server host as local root or the service user. It creates the cluster if missing, files the token under the first enabled platform administrator, audits as `system:forge`, and prints only the token on stdout, with logs on stderr. The interactive installer uses it to enroll an agent on the server host.
**Why.** Access to the host and its database already implies full control, so a local command avoids handing the installer an admin password or session.

## D-100 Service-scoped port tunnels replace WireGuard remote access

**Status.** In force. Amended by D-332. Replaces the WireGuard remote access of D-045 and D-092 and reworks the tunnels of D-091.
**Decision.**
- Remote access is removed: tables `remote_access` and `access_profiles` (migration `0003_tunnel_grants`), `forge_core::remote_access`, `forge_catalog::access`, proto `AccessAction` (tag 23 retired), the helper's `access-watchdog`, and Cedar actions `network.connect`, `network.access` and `network.manage`. `[remote_access]` is ignored with a warning. The cluster network (D-030) stays.
- A tunnel targets an `app`, a `stack` service, a `package`, a node's `ssh` port or a `raw` port. `forge-server/src/service_ports.rs` (`GET /service-ports`, `GET /servers/{id}/service-ports`) gives each port's `dial_ip`, which the agent dials only when it is loopback or its own address (`TunnelOpen` tag 7).
- `network.tunnel` (MFA) also applies to namespaces and applications. SSH reuses `terminal.open`; `network.tunnel.any` covers raw ports. With `access.manage`, an administrator may issue a `tunnel_grants` row, which admits the grantee without Cedar.
- `[tunnels] default_lifetime_hours = 8`, `max_lifetime_hours = 168`; `never` needs `allow_never_expiry` and `access.manage`. Access is re-checked every 15 s.
- Tunnels are rows in `tunnels`; rows open at server start close as `server_restart` or `unclaimed`.
- CLI: `forge tunnel open --app|--stack --service|--db|--ssh|--port`, `--for`, `forge tunnel grants`.

**Why.** The API port should be the only way in. WireGuard opened a UDP port on every gateway node, and the old tunnels lived in memory with a hand-typed port list.
**Notes.** The console lists tunnels and grants but cannot open one. Raw ports are never granted.

## D-101 Container page: shell inside a container without MFA, environment values with MFA

**Status.** In force.
**Decision.** `POST /servers/{id}/containers` with `{"op": "inspect", "reveal_env": true}` returns environment values in `result.env`. It needs the new action `container.inspect_env` under the MFA guardrail and is audited as `container.env.reveal` without the values; the `agent.command` job stores the answer without `env`. `GET /servers/{id}/containers/{container_id}/shell` opens a WebSocket like the node terminal and runs a fixed `docker exec` through `RemoteSession::shell_command`. It needs the new action `container.exec`, which is not MFA-guarded, and is audited as `container.exec` and `container.exec_close`.
**Why.** Environment values hold container secrets. A container shell is confined by the container.
**Notes.** A privileged container reaches the host, so grant `container.exec` like `terminal.open` there. An agent that does not know `reveal_env` causes `agent_update_required`.

## D-102 Applications group environments (app_groups)

**Status.** In force.
**Decision.** The product model is Application, Environment, Service. A new entity `app_groups` is the product; a `Namespace` is its environment and an `Application` row is a service. Tables, REST paths, Cedar types and audit actions keep their names; only console labels change.
- Migration `0004` adds `app_groups(id, workspace_id, name, description, created_at)` and the nullable `namespaces.app_group_id`. The name is a lower-case slug of 1 to 63 characters, unique per workspace.
- `POST /namespaces` requires `app_group_id` (400 otherwise). Existing namespaces stay unassigned until `PUT /namespaces/{id}/app-group`.
- Also: `GET /app-groups`, `GET/PUT/DELETE /app-groups/{id}`, `PUT /namespaces/{id}`, `DELETE /namespaces/{id}`. Deleting a group with environments, or an environment with applications or stacks, answers 409.
- Cedar: `AppGroup in [Workspace]`, `Namespace in [AppGroup, Workspace]`. A binding scoped `app_group:<id>` covers every environment of the product. No new actions.
- Audit: `app_group.create|update|delete`, `namespace.rename`, `namespace.delete`, `namespace.set_app_group`.
- CLI: `forge namespaces create --app-group <id|name>`, `forge namespaces list --app-group`.

**Why.** Nothing said which namespaces were the same product. Renaming existing tables and routes would have changed every client, migration, policy and audit row for a cosmetic gain.
**Notes.** Renaming `Namespace` to `Environment` in the code is deferred to a release with other breaking API changes.

## D-103 Replica or standby when a service runs on several nodes; ingress from the service page

**Status.** In force.
**Decision.** Placing a service on a second node asks for its role: Replica (active, the default) or Standby (Nginx `backup`). These are the existing `active` and `standby` instance roles (D-020); only the console changed. The service page gains a Routes panel, filtered from `GET /sites` by `targets[].app_id`, and an "Expose through ingress" action with Balancing (`round_robin`, `least_conn`, `ip_hash`, D-022) when the service has two or more replicas. Applying to edges stays a separate MFA-guarded step.
**Why.** The engine already supported multiple upstreams, backups and balancing; it only had to be reachable from where the operator places nodes.
**Notes.** Nginx `max_fails` is the only failure detection. Stateful services are not replicated by Forge.

## D-104 Self-update watchdog counts agent restarts; the update job fails on a rollback

**Status.** In force. Extends D-054. Its own amendment replaced the 30-second rule with 120 seconds.
**Decision.** While `update-pending.json` exists, the helper reads the agent unit's `NRestarts` every 5 seconds and rolls back once systemd has restarted the agent `MAX_STARTS` (3) times since the swap; the marker stores the base in `agent_restarts_base`. The 5-minute deadline stays. The `agent.update` job's `await` step fails when the node is online on another version than the target with a heartbeat more than 120 seconds after the update was sent. The agent sets `AccuracySec=1s` on its restart timer.
**Why.** A crashing agent was rolled back only at the 5-minute deadline, and the job waited out its 6-minute limit.
**Notes.** An agent that runs but cannot reach the control plane still waits for the deadline.

## D-105 Configured HTTP and TCP health checks run on the nodes; policies are pushed and reconciled by revision

**Status.** In force. Extends D-085. Changed or extended later by D-111.
**Decision.**
- The agent runs configured HTTP(S) and TCP checks (`forge-agent/src/health_probe.rs`), at most 8 at once. Target rules apply where the connection is made: link-local and metadata addresses are always refused, loopback only without `allow_remote_host`. Redirects are not followed.
- A startup check runs until the first success or `failure_threshold` failures, once per workload generation; readiness and liveness report `pending` until then.
- Exec and shell checks, and headers with a vault reference, report `unknown` with `unsupported_executor`.
- The policy travels as the existing signed app command with the new action `health` and a `forge_catalog::health::ApplySpec`. The planned `ApplyHealth` command (proto tag 35) and `app_health_applied` table are dropped.
- `revision(listen_port, policy)` is an FNV-1a content hash, `0` for defaults only. `PUT /applications/{id}/health` pushes at once; a heartbeat reporting another revision triggers a push at most once per node, application and revision every 10 minutes.
- `GET /applications/{id}/health` lists unreported checks as `unknown` with `received_at: null`.

**Why.** A stored "applied revision per node" duplicates what the node already says in every report and can disagree with it.
**Notes.** An older agent refuses the `health` action and keeps default checks. The push throttle is in server memory.

## D-106 Buckets attached to applications: a tagged vault item, injected at deploy

**Status.** Withdrawn by D-180 (Object Storage was removed). Earlier amended by D-107.
**Decision.** `POST /applications/{id}/storage` issued a bucket-limited store key and tagged its vault item `app:<application id>` and `env-prefix:<PREFIX>`, with no new table. `app_storage::deploy_env` ran in the `app.action` job and added `<PREFIX>_ENDPOINT`, `_REGION`, `_BUCKET`, `_ACCESS_KEY_ID` and `_SECRET_ACCESS_KEY` to the environment sent to the node, leaving the stored environment untouched. Attach and detach needed `deploy` on the namespace and `storage.manage` (MFA) on the store, and were audited as `application.storage.attach` and `.detach`.
**Why.** Attaching a bucket had meant pasting endpoint, bucket and key into the environment by hand. Injecting at deploy kept the secret only in the vault.
**Notes.** Changes took effect at the next deploy. If recording the key in the vault failed, the key was deleted again.

## D-107 An object store can belong to an environment

**Status.** Withdrawn by D-180 (Object Storage was removed). Amended D-106; followed by D-108.
**Decision.**
- `ObjectStore` got a nullable `namespace_id` (migration `0005_object_store_owner.sql`); `NULL` meant shared. `put_object_store` wrote it on insert only; afterwards only `set_object_store_owner` changed it.
- For an owned store the API also accepted `view` and `storage.data` held on the owning namespace (`owner_grants` in `api/storage.rs`). `storage.data` `appliesTo` gained `Namespace`.
- Attaching a bucket to a service of the owning namespace needed `deploy` only, as did every detach. Other stores still needed `storage.manage` (MFA).
- `PUT /object-stores/{id}/owner` set or cleared the owner, audited as `storage.owner.set`. Assigning needed `storage.manage` on the store and `deploy` on the namespace, and answered `409 attached_elsewhere` without `force: true`.
- Callers admitted only through the owning namespace got a reduced store (`limited: true`).
- `DELETE /namespaces/{id}` answered `409` while the namespace owned a store.

**Why.** A team with a role on one environment could not see its store without a role on the node, and attaching needed MFA even for that environment's own store.
**Notes.** The boundary was the store, not the bucket: the owning environment's roles reached every bucket.

## D-108 Bucket grants: one person, one bucket, through Forge

**Status.** Withdrawn by D-180 (Object Storage was removed).
**Decision.**
- A grant was a row in `bucket_grants` (migration `0006_bucket_grants.sql`) with access `read` (default) or `readwrite`. The port was `forge_core::storage::BucketGrantRepository`; the rules lived in `BucketGrants` in `forge-server`. The Cedar schema did not change.
- Access went through Forge only; no S3 key was issued. The four object endpoints asked role rules first, then looked for a live grant (`authorized_for_bucket`). A grant-only caller saw a reduced store with `by_grant: true`.
- A grant was read on every request and counted while not revoked, not expired and its holder not disabled. It never counted for AI connectors (`grants_apply`).
- Managing and listing a store's grants needed `storage.manage` with MFA. `GET /object-stores/grants/mine` listed the caller's own.
- No expiry by default; `lifetime_minutes` (1 minute to 10 years) or `expires_at` set one. One live grant per person and bucket (`409`).
- Deleting or recreating a bucket through Forge revoked its grants (`storage.grant.revoke`).
- The `Access` enum moved to `forge_core::storage::BucketAccess`.
- CLI: `forge storage grants`, `grant-create`, `grant-revoke`, `my-grants`.

**Why.** Access to a store was all or nothing; the owner wanted access per person and bucket without a role, as with tunnel grants (D-100).
**Notes.** Grant lists returned the newest 200 by default, at most 500.

## D-109 The CLI drives a deployment end to end; a container deploy installs Docker Engine

**Status.** In force.
**Decision.**
- CLI names follow the console: `forge applications` is the API's `app-groups`, `forge apps` the service (API `applications`), `forge namespaces` the environment (D-102).
- `forge apps create | update` and `forge clusters ingress set` build the REST body from `--file`, flags, or both; an update without a file starts from the stored definition. Bodies pass the schema check of D-077.
- Secrets never come from argv: `--secret-env KEY` reads stdin, `KEY=@FILE` a file, and `KEY=value` is refused.
- `forge storage object-upload | object-download | object-delete` use the store's object endpoint (D-108).
- `POST /applications/{id}/deploy` installs Docker Engine with the App Store's install job (`package.manage`, MFA) before the deploy jobs, only when Forge has no Docker Engine installation for the node and the node answers that Docker is not available. The server asks with a read-only `docker info` command and waits at most 15 seconds.
- The control plane recognises the node's answer by `forge_catalog::apps::DOCKER_UNAVAILABLE`, which the agent also uses.
- A container answer without a state, such as a `follow` segment, keeps the instance's last state.

**Why.** Setting up the lab with the CLI alone needed `forge api request` for many steps, and a container deploy failed on a node without Docker.
**Notes.** An offline node gets no install, and the per-node deploy action installs nothing. `SiteSpec.upstreams` defaults to an empty list.

## D-110 Alarm notifications: channels, policies and an outbox with durable delivery (issue #11, slice 3)

**Status.** In force. Builds on D-087. Includes the amendment from its security review. Changed or extended later by D-111.
**Decision.**
- `forge_core::notifications` defines channel, policy, delivery and the port `NotificationRepository`; the service is `forge_alerts::notify::Notifier`. Channel kinds are `webhook` and `slack`.
- `open_alarm` and `close_alarm` insert an `alarm_transitions` row (`fired`, `resolved`, `ended`) in the alarm's transaction. `Notifier::plan` marks a transition planned and inserts its deliveries, each with a unique `dedupe_key`, in one transaction.
- `Notifier::dispatch` leases a due delivery with one conditional `UPDATE`, not a job. Delivery is at least once (`X-Forge-Delivery`). Retries use `forge_core::Backoff` up to `[alerts] delivery_attempts` (default 6). Two timeouts in a row pause a channel for 60 s.
- Reminders use `repeat_interval_secs` (5 minutes to 7 days), at most 50 per alarm and channel.
- `X-Forge-Signature: v1=<hex HMAC-SHA256>` covers `<X-Forge-Timestamp>.<body>`, keyed by the vault item `secret_item` (at least 16 bytes).
- The webhook URL is sealed and never returned or logged. `notify::target` allows HTTPS only unless `webhook_allow_http`, `webhook_allow_loopback` or `webhook_allow_private` is set, refuses IPv6 transition prefixes (`forge_catalog::health::transition_address`), and runs at save and at every connection. No redirects, no proxy, 5 s to connect, 15 s in all.
- New action `notification.manage` (MFA) covers channels, `alert.manage` policies, `alert.view` reading. `POST /notification-channels/{id}/test` allows one test per channel per 10 s.

**Why.** A transition and its notification intents must not be lost between two writes, and a webhook must not reach what only the control plane reaches.
**Notes.** Migration `0007_notifications` adds five tables. Final deliveries are deleted after 30 days.

## D-111 Command health checks run in the root helper by reference; vault header values are fetched per check; target rules hold at probe time (issue #12, slice 3b-3)

**Status.** In force. Extends D-105 and applies the `transition_address` rule of D-110 to health checks.
**Decision.**
- The root helper runs exec and shell checks. The signed app command `health` also goes to the helper, which stores them in `/var/lib/forge-agent-helper/health/<ns>--<app>.json`. The agent sends the unsigned request `health_check` with a reference only. The helper refuses another revision, a policy issued before the one it holds (`issued_at_ms`), and one not received for 30 minutes (`PolicyExpired`).
- Native apps: a `health-worker` runs as the app's account in a cgroup v2 (`pids.max` 64, `memory.max` 256 MiB) under Landlock ABI 3 or later, and ends with `cgroup.kill`. Otherwise it does not run (`NotConfined`, `NotContained`).
- Containers: Engine API exec in `forge-app-<ns>-<app>`, only with the label `forge.app = <ns>/<app>`.
- `show_output` (default off) reports the last 160 printable bytes of a failed run. At most 4 command checks per node and 2 per application run at once.
- Vault header values come from `POST /agent/v1/health-secrets` (mTLS). `HealthSecrets::resolve` re-checks the saver recorded in `app_health_authority` (migration 0008) for `secret.read`. Grants last 300 s; use is audited as `application.health.secret_use`.
- `HealthPolicy::validate` and the agent's `allowed_targets` apply `transition_address`. Remote-host policies carry `ApplySpec::fleet` (at most 2048 addresses), which the agent refuses as targets.

**Why.** The unprivileged agent cannot switch accounts or reach Docker, a vault value must never sit in the policy on the node, and remote targets were checked only at save.
**Notes.** Native command checks need Linux 6.2 or later. Changing the listening port changes the revision, so vault-header checks turn `unknown` until the policy is saved again.

## D-112 Silences and maintenance windows hold back notifications, never evaluation (issue #11, slice 4)

**Status.** In force.
**Decision.**
- `forge_core::silences::Silence` has a scope, optional rules, optional `min_severity` and `max_severity`, `starts_at`, an exclusive `ends_at` and a required reason. A maintenance window is a silence that starts in the future. State (`scheduled`, `active`, `expired`) is derived from the clock, never stored.
- Only the end can change after creation: extend or end now.
- Only `Notifier::gate` reads silences, just before a send. A covered delivery gets the final status `suppressed` with `silence_id`. Matching is on workspace, scope, rule and severity, not on an alarm id. An alarm worse than `max_severity` is not silenced.
- After the silence ends, `release_suppressed` sends at most one message per alarm and channel, marked `after_silence`.
- Changes need `alert.manage` on everything the scope names and are audited as `alert.silence.create`, `alert.silence.extend` and `alert.silence.end`. `alert.view` and `alert.manage` now also apply to a cluster, namespace, server and application.
**Why.** Operators must be able to stop pages during planned work without losing alarm history, and D-087 and D-110 require that evaluation never sends and sending never writes to an alarm.
**Notes.** Limits: 1 minute to 30 days long, up to 365 days ahead, 50 unended silences per person, 200 per workspace, 100 rules, 100 scope ids. Migration `0009_silences` adds `silences` and the `silence_id`, `after_silence` and `released_at` columns on `notification_deliveries`.

## D-113 Email notifications via lettre; allow 0BSD for quoted_printable only (issue #11)

**Status.** In force.
**Decision.**
- `lettre` 0.11 with default features off is a dependency of `forge-server` only. `deny.toml` allows 0BSD for `quoted_printable` alone. `nom` 8 next to `nom` 7 is accepted until `x509-parser` moves.
- `forge-alerts` owns the `MailTransport` port (`mailbox()`, `send()` of an `OutboundMail`). `forge-server::notify_mail::SmtpMailer` is the only lettre user, wired in `state.rs`.
- Channel kind `email` stores non-secret settings as JSON in `notification_channels.email` (migration `0010_email_channels`): host, port (587, 465 or 25 by TLS mode), `tls` (`starttls` default, `tls`, `none`), user name, sender, 1 to 20 recipients, subject prefix. The password is sealed in `sealed_url`, write-only, never returned, logged or audited.
- The SMTP host passes the webhook target rules on save and on send. STARTTLS is never opportunistic. `tls = none` needs `[alerts] webhook_allow_http` and is refused with a user name.
- `SendOutcome::Smtp(code)`, failure class `smtp_reply`: 2xx sent, 4xx retried, 5xx failed at once. The code is kept in `last_http_status` and `http_status`; the reply text is never stored.
**Why.** A hand-written SMTP client would have to get the TLS upgrade and MIME encoding right, so a library is the smaller risk. TLS is rustls on `ring`, with no OpenSSL.
**Notes.** Values are stripped of control characters and cut to 200 characters. `Date` comes from the `Clock` port. The CLI reads the password with `--smtp-password @FILE|@-`. This entry sends plain text only.

## D-114 Container shells run through the agent link and the root helper

**Status.** In force. Amended by D-332.
**Decision.**
- A signed `ContainerExecOpen` (proto tag 39; 35 stays reserved, 36 and 37 are skipped) asks the agent for a shell. Its allow-list name is `container_exec`: new enrollments allow it, existing agents must add it.
- The agent forwards the signed command to the root helper, which verifies it with its own pin, refuses replays by operation id, and enforces `idle_secs`, `lifetime_secs` and `expires_at_ms` itself. A helper without a pin refuses.
- The helper drives the Docker Engine API exec and speaks `forge_proto::exec_frame` frames (`[kind u8][len u32][payload]`, payload at most 64 KiB).
- The agent dials `/agent/v1/exec/<session>` with a single-use token in `x-forge-exec-token` (as tunnels, D-091). The server's `container_exec.rs` adapts the stream to `ShellReader`/`ShellWriter`, so SSH terminal limits apply (30 s access re-check, 30 min idle, 12 h lifetime).
- The server gates on the node fact `container_exec`, not on agent versions (as D-069). A missing fact answers `409 agent_update_required`.
- Without `login=` the shell takes the agent path. `login=` opts in to the SSH path of D-101. There is no automatic fallback.
**Why.** The SSH path needed a terminal account and passwordless `sudo` on the host for a task inside a container.
**Notes.** `container.exec` on a node covers every container on it. The shell runs as the image's default user. Limits are eight shells per node and eight per user. Audit actions are `container.exec` and `container.exec_close`. Linux only; Windows nodes get `409`.

## D-115 Postgres runs a patched copy of migration 1, with the original checksum

**Status.** In force.
**Decision.** `0001_initial.sql` stays as released. On Postgres, `Store::connect` runs a copy of the migrator in which migration 1 declares `servers.cluster_id` without its constraint and adds `servers_cluster_id_fkey` with `ALTER TABLE` at the end. The copy keeps the original checksum. The patch is an exact string match and fails loudly if the text differs.
**Why.** Postgres rejects the forward reference to `clusters` that SQLite accepts, so `forge-server init` failed on Postgres. Editing the released file would break existing SQLite installs.
**Notes.** New migrations must not reference a table before it exists. A test uses `FORGE_TEST_POSTGRES_URL` when set.

## D-116 Local-names sync: debounced passes, shared lists, batched reads (amends D-084)

**Status.** In force. Amends D-084.
**Decision.** A poke waits `DEBOUNCE` (2 s), and further pokes fold into one more pass. A pass reads servers, instances, applications (`get_applications`, 200 ids per query) and the suffix once for the whole fleet. Lists are built once per (fabric, loopback owner) and shared as `Arc`s. A changed list goes to a node at most once per `CHANGE_GAP` (10 s). `latest_for` reads up to 50 keys per statement, and `apply` reads `MAX(seq)` once per batch under a per-store async lock. fleet-sim agents allow only `ping` and `collect_facts`.
**Why.** At 1,000 agents every heartbeat from a node without a list triggered a full rebuild, and a reconnect storm took 47 s on SQLite.
**Notes.** During a burst a node may hold a list up to 10 s old. The API and agent protocol are unchanged.

## D-117 Policy recipients: email people by user and role, resolved per alarm (issue #11)

**Status.** In force.
**Decision.** A notification policy gets `email_channel`, `email_users` (up to 100) and `email_roles` (up to 20), stored in `notification_policies.email_recipients`. `forge-alerts` resolves recipients at plan time through a `People` value: named users plus role holders on the alarm's resource or an ancestor (`ResourceRef::is_within`), all of whom must pass `alert.view`, capped at 200 addresses. There is one delivery per alarm event, policy and channel (dedupe key `…|people`), and the result is snapshotted in `notification_deliveries.recipients` for retries. People are sent blind copies (`OutboundMail::bcc`). Only `notification.manage` holders see addresses.
**Why.** Fixed address lists go stale as role bindings change and leak addresses to channel managers.
**Notes.** Migration `0011_policy_recipients`. An empty set is stored as `cancelled` with `no recipients`.

## D-118 Alert subjects for nodes, services, databases and certificates; rule templates (issue #11)

**Status.** In force.
**Decision.**
- New heartbeat subjects in `measures.rs`, with no agent change: `node.disk.max_used_percent` (the fullest local volume), `node.swap.used_percent`, `node.load.per_cpu` (unit `ratio`) and `node.uptime.seconds`. There is one disk series per node; `node.volume.used_percent` is not provided.
- `ControlPlaneSource` computes subjects from the registry on each pass, valid for two passes: `node.cert.expires_in_days`, `app.instance.state`, `app.deploy.status`, `package.state`, `package.status` and `tls.cert.expires_in_days`. They are not recorded as observations.
- `EntityKind` gains `installation` and `certificate`, and `RuleScope` gains `installations {ids}` and `certificates {ids}`. They are not Cedar entities: visibility is checked on the installation's node or the certificate's workspace.
- `forge_alerts::catalog` is the one definition of subjects. `check_subject` refuses unknown or wrongly scoped subjects on save with `400`. An unknown `node.*` subject is still accepted on a node scope.
- Templates are typed (`AlertTemplate` with a `forge_rules::RuleSpec`).
- API: `GET /alert-subjects` and `GET /alert-rule-templates`. CLI: `forge alerts subjects`, `forge alerts templates` and `create-rule --template`.
**Why.** The subject list was hard-coded in the console, a typo saved a rule that never fired, and operators had to build every common rule by hand.
**Notes.** A database port check (`package.port.reachable`) is not done. Alarm messages name an installation or certificate by id.

## D-119 Alert emails carry a designed HTML part next to the plain text (issue #11)

**Status.** In force.
**Decision.** An email notification is `multipart/alternative`: the unchanged plain-text body, then `multipart/related` with an HTML rendering and the brand mark as an inline PNG (`Content-ID: <forge-mark@orbyn-forge>`). `forge_alerts::notify::email::html` builds the HTML from the same `Payload`, and `OutboundMail.html` carries it. Every dynamic value goes through `mail_plain` and one `escape` helper. The only `href`s are the console URL, when it is an absolute `http(s)` URL.
**Why.** Operators read alarm mail on phones and in Outlook. Plain text stays for filters, text-only clients and screen readers.
**Notes.** Inline styles only, with no script or remote image. The mark is `src/forge/crates/apps/forge-server/assets/email/forge-mark-128.png`, compiled in with `include_bytes!`. No new dependency.

## D-120 Runtime public address; Forge published on a domain through an ingress; Settings and Profile

**Status.** In force. Changed or extended later by D-167.
**Decision.** A runtime public address (`server.public_address` in the settings store, type `forge_core::public_address::PublicAddress` on `Services` and in `NotifyConfig`) overrides `public_url` for every link people follow. It is an origin only, at most 255 characters. Changing it needs `system.update` on the platform and an MFA-verified session, and is audited as `server.public_address.update` or `.clear`. Allowed browser origins are exactly those of `public_url` and the public address; `Host` is never trusted. Cookies are `Secure` when `cookie_secure = true` or a peer in `[security] trusted_proxies` sends `X-Forwarded-Proto: https`. The per-user console page becomes Profile (`/profile/<section>`); `/settings` is server-level.
**Why.** Forge must also be reachable on a domain through an ingress edge that terminates TLS.
**Notes.** CLI: `forge settings public-address get|set|clear` and `forge-server public-address get|set|clear` (restart to apply). Passkeys and the MCP OAuth issuer stay on `public_url`.

## D-121 Application Explorer: a view of `/app-groups`, joined in the browser (issue #74)

**Status.** In force.
**Decision.** The Application, Environment, Service tree is a third view (Explorer) of the Applications page, with its state (`view`, `sel`, `q`) in the URL. The tree is joined in the browser from existing list endpoints; no tree endpoint was added. Two server additions avoid per-row requests: `GET /applications/health-summary` (up to 500 applications, filtered by `health.view`) and `can_deploy` on application views (checked with `can_many`). The server still authorizes each action.
**Why.** The additions keep the Explorer free of per-row requests and let the console disable actions it knows are refused.
**Notes.** The "All nodes" log view merges up to eight follow loops in the browser. List endpoints are still unbounded.

## D-122 Direct port tunnels over the node's SSH (issue #35, phase 2)

**Status.** In force.
**Decision.** `forge tunnel open --direct` connects to the node's SSH endpoint; the tunnel is still held through the server (`POST /tunnels` with `direct: true`). Per connection, `POST /tunnels/{id}/ssh-cert` re-runs the access check and returns a 60 s certificate with principal `forge.<server_id>.forge-tunnel` (D-069), extension `permit-port-forwarding` and key id `forge-tunnel/<tunnel>/<address>/<port>`. sshd passes the key id to the principals command (`ssh-principals %u %i`), and the helper answers `restrict,port-forwarding,permitopen="<address>:<port>"`. A `Match User forge-tunnel` block limits the account to local TCP forwarding. The agent reports the fact `ssh_tunnel`.
**Why.** The relay doubles the path and puts all traffic on the control plane.
**Notes.** Closing a tunnel cuts only new connections at once. No byte counts are recorded. Windows nodes are not supported.

## D-123 User groups, held-over grant checks and service-level authorization (issue #13, phase 2)

**Status.** In force.
**Decision.** Access profiles (D-086) can be assigned to groups; grants are a union. Cedar gains `entity Group` and `User in [Group]`. Migration `0012_access_groups.sql` adds `group_assignments`, `access_groups` and `access_group_members`; `profile_assignments` keeps its shape. Group CRUD needs `access.manage` and membership needs `user.manage`, both on the workspace; adding a member needs MFA and passes the escalation guard. The guard and `GET /access/effective` judge actions as held over a scope, without schema validation. Services are authorized on the `Application` itself (`view`, `deploy`, `job.create`), and `app_group` is a new assignable scope.
**Why.** Assigning profiles per person does not scale, and a separate table avoids changing a released one.
**Notes.** Privileged-mount deploys stay on the environment (`stack.privileged`). Groups are local to Forge and audited as `group:<id>`.

## D-124 Restricted personal access tokens (issue #13)

**Status.** In force.
**Decision.** A personal API key can carry a ceiling, `restrictions: [{scope: "<kind>:<id>", actions: [..]}]`, with 1 to 50 entries (`MAX_TOKEN_GRANTS`), stored in `api_keys.restrictions` (migration `0013_token_restrictions.sql`). `NULL` means all of the owner's access. A request is allowed only when the owner is allowed and an entry covers the action and resource (`ceiling_allows`); `can`, `can_many` and `holds_over` apply the same intersection. The creator must hold every listed action, otherwise `403` `escalation`. The CLI takes `--allow <kind>:<id>=<action>[,…]`.
**Why.** A CI key for one environment should not carry an administrator's whole reach, and a ceiling means the key never exceeds its owner.
**Notes.** Jobs are checked against the ceiling at submit time only. Service-account tokens are not restricted this way.

## D-125 Docker Engine API over mutual TLS

**Status.** In force.
**Decision.** A node's dockerd can listen on TCP (default `2376`) with mutual TLS, and the control plane forwards the Engine API at `/api/v1/servers/{id}/docker/engine/{path}`. Jobs `docker.endpoint.enable` (`prepare`, `sign`, `apply`, `verify`) and `docker.endpoint.disable` (`remove`, `forget`) manage it. A per-node Docker CA, sealed in `docker_endpoints` (migration `0014_docker_endpoints.sql`), signs dockerd's certificate and 24 h client certificates. Calls are deny-by-default against a catalog of 108 endpoints in `forge-docker`, mapped to existing actions: `server.manage`, `container.manage`, `container.exec` and `server.command` (MFA). Non-read calls are audited as `docker.api`.
**Why.** The user chose direct mutual TLS to offer the whole Engine API without re-implementing each call as an agent command.
**Notes.** The port is root-equivalent, so limit it with `listen` and a firewall. Enabling restarts dockerd (`acknowledge_restart`). Linux with systemd only.

## D-126 YAML deployments and release orchestration of services (issue #73)

**Status.** In force.
**Decision.**
- A `forge/v1` `Deployment` document (`forge.deploy.yaml`) describes one release of one service in one environment. Applying it creates an immutable, numbered release and a deployment that rolls it out (migration `0015_releases_deployments.sql`). `POST /applications/{id}/deploy` keeps deploying in place.
- Start-first strategies run the new release in slot `a` or `b` (`forge-app-<ns>-<app>--<slot>`) on host ports 20000 to 29999, allocated in `deploy_ports`.
- A pure planner in `forge-catalog` produces steps (`start`, `gate`, `route`, `wait`, `approve`, `stop`) and refuses unsafe plans, such as full-fleet stop-first without `allowDowntime`.
- One `deploy.rollout` job stores the plan and a `step` counter, so it resumes where it stopped. A `deployment_locks` row allows one active deployment per service (`409`).
- A `route` step writes slot weights and re-applies each endpoint as its last applier. Sites gained `weights`.
- New agent app actions: `probe`, `retire` and `stage` (into `<home>/releases/<n>`).
- New Cedar action `deploy.approve` (`platform_admin`, `workspace_admin`, `operator`), never on one's own deployment.
**Why.** CI needs a declarative file and one command that exits with the rollout's outcome, and zero-downtime rollouts need two copies on one node behind edges Forge already controls.
**Notes.** Slotted strategies need a Forge endpoint and edge access to TCP 20000 to 29999; native services must listen on `$PORT`. Rollback restores definition, artifact and env, not data. Linux nodes only.

## D-127 Two databases: operational and analytics

**Status.** In force.
**Decision.** Forge has an operational database (SQLite or PostgreSQL, default `forge_op`) and a separate analytics database (default `forge_op_analytics`; engines `embedded`, alias `chdb`, and `clickhouse`). `forge.toml` gets `[database]` and `[analytics]`; `database_url` still wins when set. Passwords come from `password_file`, `FORGE_DATABASE_PASSWORD` or `FORGE_ANALYTICS_PASSWORD`, never a URL. `forge-server db check [--create] [--allow-shared]` exits 4 on an unusable target. `postgres` is now a default feature. The embedded engine is the ClickHouse binary run as a supervised child on `127.0.0.1`. Node history lands in `node_metrics_1m`, `node_top_processes_1m` and `node_metrics_1h`.
**Why.** Logs and metrics grow without bound, and operations must keep working when analytics is down. Linking chDB would need `unsafe` FFI.
**Notes.** Forge never drops a database. Endpoints: `GET /servers/{id}/history`, `/servers/{id}/report`, `/analytics/status`.

## D-128 Seq-compatible application logs

**Status.** In force. Changed or extended later by D-135.
**Decision.** Applications send logs with the Seq ingestion API. `POST /api/events/raw` accepts CLEF lines or `{"Events":[...]}`, authenticated by `X-Seq-ApiKey`, and answers 201. Each ingest key belongs to one application; tokens start with `flk_` and are stored as SHA-256 in `log_ingest_keys`. Managing keys needs `log.manage`; reading needs `log.read`. Events go to `app_logs` in the analytics database, ordered by `(application_id, ts, id)`; retention `app_logs_days` (default 30) counts from `ingest_ts`. Search compiles to parameterized SQL; raw SQL is never accepted.
**Why.** Seq's protocol is the most widely supported structured-log target, so no SDK per language is needed.
**Notes.** When analytics is down ingest answers 503 and the sender retries.

## D-129 Removing a node deletes it; no soft delete

**Status.** In force.
**Decision.** `DELETE /servers/{id}` (`forge nodes remove`) revokes the node's certificate and then hard-deletes the node and everything recorded for it in one store transaction (`ServerRepository::delete_server`). It needs `server.manage` and the same confirmations as revoke. The control node cannot be removed. Queued jobs on `server:<id>` are cancelled. A stack on that node alone is deleted. The audit log and the `revoked_certificates` row are kept.
**Why.** A re-enrolled machine should start fresh under the same name. Soft delete would need a filter on every query, and nothing needs the old rows back.
**Notes.** Nothing runs on the machine: containers and files stay until the operator removes them.

## D-130 Cross-platform developer scripts in Python; sccache per machine

**Status.** In force.
**Decision.** The developer and lab scripts (`scripts/dev/*.py`, `scripts/setup_testing/publish.py`, `scripts/setup_testing/perf/*.py`) are Python 3 with the standard library only, replacing their PowerShell versions. sccache is turned on per machine with `rustc-wrapper` in the user-level `~/.cargo/config.toml`. `scripts/dev/build_env.py` reports the setup and sweeps old artifacts.
**Why.** Development moved to Linux hosts as well as Windows, and a Python process cannot change its parent shell as the dot-sourced `build-env.ps1` did.
**Notes.** `install.ps1` and the PowerShell catalog recipes stay PowerShell. The repository's `.cargo/config.toml` never sets `rustc-wrapper`, because CI and `cross` have no sccache.

## D-131 Public website and docs at forge.orbyntech.com; free binaries, private source

**Status.** In force. Changed or extended later by D-153.
**Decision.** `website/` holds the public website (React 19, TypeScript, Vite, Tailwind v4), pre-rendered to static HTML by `website/scripts/prerender.mjs`. The Starlight docs move under `/docs/` (`base: "/docs"`). One image (`website/Dockerfile`) serves both, pushed to GHCR by `.github/workflows/website.yml`. The brand lives in `website/src/styles/tokens.css`. Releases stay in the public `orbyntech/forge-releases` repository (`RELEASE_REPO`) under the Orbyn Forge Free Use License (`scripts/packaging/LICENSE.txt`); the source repository stays private until it is opened.
**Why.** One origin gives one design and direct links into the docs, and pre-rendering gives crawlers real content.
**Notes.** The workspace `Cargo.toml` still says `license = "Apache-2.0"`.

## D-132 RHEL-family parity checks and arm64 in CI

**Status.** In force.
**Decision.** RHEL, Rocky and Alma (8 and 9) are first-class targets, and arm64 Linux builds run in CI. `--db-local` installs the PostgreSQL server, enables the `postgresql:15` stream on EL8 and switches `pg_hba.conf` local TCP logins from `ident` to `scram-sha-256`. Both installers run `restorecon`. The agent opens the WireGuard port in firewalld. The CI static musl job covers x86_64 and aarch64 through `cross`, which uses its own target directory.
**Why.** The docs listed RHEL and arm64 as supported, but nothing tested either, and `--db-local` would have failed on RHEL.
**Notes.** The install test is `scripts/packaging/test-install.sh rockylinux:9`. arm64 is only smoke-tested under QEMU.

## D-133 Release archives are hashed in a stream, not in memory

**Status.** In force.
**Decision.** A native release archive is still downloaded by `curl` as the app's account, now under `prlimit --fsize`, so the 2 GiB limit holds without a Content-Length. The agent hashes the file in 64 KiB chunks with `self_update::sha256_nofollow` inside `spawn_blocking` and compares the SHA-256 before unpacking. Agent self-update uses the same helper. Unpacking is unchanged (`tar` or `unzip`).
**Why.** Reading the archive into memory could use up to 2 GiB of RAM and blocked the async runtime.
**Notes.** The file explorer's extractor was not adopted because it writes every file as `0644` and skips links, which release archives need.

## D-134 MFA is each user's choice by default

**Status.** In force. Revises D-064.
**Decision.** `[security] require_mfa` now defaults to `false`. A user who enrolls TOTP or a passkey is always asked for it at sign-in, but no operation asks for MFA or step-up; browser sessions and API keys count as MFA-verified for guarded actions. Connector sessions still never do (D-063). `forge-server mfa on`, `FORGE_REQUIRE_MFA=true` or `install.sh --mfa required` restore step-up, and `allow_elevated_tokens` then applies again.
**Why.** The owner wants MFA to be a personal sign-in choice that never blocks operations.
**Notes.** An upgrade does not touch an existing `require_mfa = true`. Capabilities `security.mfa_required` and `dev.skip_mfa` are unchanged.

## D-135 Log ingest is batched across requests

**Status.** In force. Revises D-128.
**Decision.** `POST /api/events/raw` queues parsed events for one writer task per server (`log_batcher`), which lingers up to 100 ms and writes one insert of at most 20,000 rows. Each request is answered after its batch is inserted: `201` still means stored, and a failed insert answers every waiting request with `503`. The queue holds 4,096 requests; when full, ingest answers `503` `ingest_busy` at once.
**Why.** With 200 concurrent senders, one insert per request failed 88% of requests with `TOO_MANY_SIMULTANEOUS_QUERIES`.
**Notes.** Nothing is held in memory past the answer, so a crash loses no acknowledged event.

## D-136 Analytics retention and resource limits change at runtime

**Status.** In force. The cgroup part is superseded by D-140.
**Decision.** Administrators change analytics settings at runtime through `GET`/`PUT /api/v1/analytics/settings` (Cedar action `analytics.configure`, platform admins, MFA guardrail). `forge.toml` gives defaults; overrides are stored as `analytics.overrides` and published on a `watch` channel. Retention per stream is applied with `ALTER TABLE .. MODIFY TTL` and read back. The engine memory budget (default 1,024 MiB) rewrites `config.xml`. Search, ingest and disk-protection limits are settable; over limit, search answers `503` `search_busy`. Each setting reports `applied`, `pending`, `pending_restart`, `failed` or `external`, and changes are audited.
**Why.** Retention and limits depend on host and data volume, and a restart interrupts the control plane.
**Notes.** The CPU quota and hard memory limit originally used a cgroup v2 with `Delegate=cpu memory`; see D-140.

## D-137 Every Docker container's logs and metrics are collected

**Status.** In force.
**Decision.** The root helper follows every running container's output and samples resources once a minute. The agent polls it with the unsigned helper request `container_telemetry` and sends `Heartbeat.container_logs` and `NodeMetrics.containers`. Collection is on by default; `node.<id>.container_telemetry` (`enabled`, `exclude`) limits it. The helper moves its per-container cursor only after `HeartbeatResponse.container_logs_ack`; its buffer holds 20,000 lines or 16 MiB. The server attributes lines by `forge.app` and `forge.stack` labels. Lines go to `app_logs` (now ordered by `(server_id, ts, id)`, `source = ingest | container`), samples to `container_metrics_1m` and `container_metrics_1h`.
**Why.** Operators expect all container output and usage in one place without per-app setup.
**Notes.** The unsigned request is an exception to D-068. Delivery is at least once.

## D-138 One vocabulary: Project → Environment → Service

**Status.** In force.
**Decision.** The levels are Project, Environment and Service in every layer: tables (`projects`, `environments`, `services`), REST paths (`/api/v1/projects`, `/api/v1/environments`, `/api/v1/services/…`), fields (`project_id`, `environment_id`, `service_id`), Cedar types (`Project`, `Environment`, `Service`), access scopes (`project:`, `environment:`, `service:`), audit actions, alert scopes and the CLI (`forge projects`, `forge environments`, `forge services`). A service's runtime is `systemd` or `container`; the `job` runtime, its `schedule` field and the `run` action are removed. This is a hard break with no aliases.
**Why.** D-102 changed only console labels, and a release that needs a fresh database (D-139) can rename everything without a migration path.
**Notes.** `forge tunnel --app`, ingress target kind `app` and node names `forge-app-<environment>-<service>` are unchanged.

## D-139 One baseline migration; fresh database for this release

**Status.** In force.
**Decision.** The SQL migrations are squashed into one baseline, `0001_initial.sql`, and the analytics schema restarts at version 1. Every later change is a new migration file after the baseline, and a released one is never edited. Upgrading a database or analytics store made by an earlier build is not supported: this release starts on an empty data directory. `reference/upgrade-notes.md` states it.
**Why.** One baseline makes the schema readable in one file, and a release that already breaks the API and the CLI (D-138) is the cheapest point to drop the upgrade path.

## D-140 Engine limits without cgroups

**Status.** In force. Replaces the cgroup limits of D-136.
**Decision.** Limits apply to the embedded engine only and need no privileges. `memory_budget_mb` is ClickHouse's `max_server_memory_usage`; the hard limit `memory_limit_mb` is removed (`forge.toml` still parses it and warns). `cpu_quota_vcpu` is a hard cap by CPU affinity, rounded up to whole CPUs, set with `rustix`'s safe `sched_setaffinity` on a short-lived spawning thread and re-applied through `/proc/<pid>/task`. For an external ClickHouse, `PUT /api/v1/analytics/settings` refuses CPU and memory settings with `409 managed_externally`, and the `external` apply status is gone. The installer no longer writes `Delegate=cpu memory`.
**Why.** The cgroup approach failed in any unit without delegation and put `forge-server` under a cgroup it managed.
**Notes.** Whole-CPU rounding is coarser than a CFS quota. The embedded engine stays Linux-only.

## D-141 The analytics worker process

**Status.** In force.
**Decision.**
- All analytics work moves into `forge-analytics-worker` (`src/forge/crates/apps/forge-analytics-worker`), a child of `forge-server`, which keeps no analytics data, buffer or queue.
- The worker owns the `AnalyticsStore`, buffers, the log batch writer, CLEF parsing and attribution, searches, retention and tuning, and the embedded engine as its own child. Its composition root is `wiring.rs`.
- `forge-server` keeps ingest keys, collection settings, overrides with validation and audit, permission filtering, and the attribution maps, rebuilt every 15 s. Handlers call the worker through the `forge-core` ports `AnalyticsReader` and `TelemetrySink`.
- The protocol (`forge-analytics-proto`) uses a Unix socket in `<data_dir>/analytics-worker/` (loopback TCP on Windows). Frames are `u32 header length | u32 blob length | JSON header | blob`, capped at 16 MiB per request and 32 MiB per response. Connections start with `Hello { secret, protocol }`; the secret is passed on stdin. The pool holds at most 16 connections.
- The worker restarts with back-off (1 s doubling to 60 s) when it exits, misses three pings 5 s apart, or passes `[analytics] worker_memory_limit_mb` (default 2048). Restarts are audited as `analytics.worker.restart`. While down, endpoints answer `503 analytics_worker_down`.
- Container batches are remembered in an LRU of 8,192 entries, so a resent batch is not written twice.
**Why.** A capacity benchmark broke one server between 1,000 and 2,000 nodes because the analytics backlog sat in `forge-server` memory.
**Notes.** A worker restart loses the node samples of the open minute. Seq/CLEF ingest is at least once. No new systemd unit.

## D-142 Agent spools and direct upload to the analytics worker

**Status.** In force. Changed or extended later by D-145.
**Decision.** Each agent keeps a disk spool and uploads it straight to the analytics worker, so analytics data no longer passes through `forge-server`.
- File format (`forge_core::spool`): zstd-compressed NDJSON named `<node-id>-<file-id>.ndjson.zst` with a UUIDv7 file id, a header line `{"v":1,...}` and rows of kind `log`, `container_log`, `node_minute`, `top_process` or `container_minute`. The node id in the file is never trusted.
- Spool (`forge-agent/src/spool.rs`): sealed at 4 MiB raw or 10 s through `.tmp`, fsync, `.ready`; uploaded oldest first and deleted only after the worker's ack. Limits are a 512 MiB cap, a 256 MiB free-disk floor, 72 h maximum age and zstd level 1. Tuning comes from `[analytics.spool]` in heartbeat responses.
- Local listener (`log_listener.rs`): Seq-compatible `POST /api/events/raw` on `127.0.0.1:5341` and the Docker bridge gateway, never a wildcard. `X-Seq-ApiKey` is hashed and compared in constant time; bodies are capped at 1 MiB and a full spool answers 429. Deployed services get `FORGE_LOG_URL`.
- Upload listener (worker `ingest/upload.rs`): HTTP/2 over mTLS on `[analytics] worker_agent_listen` (default `0.0.0.0:55132`); agents learn `worker_agent_url` at enrollment and in heartbeats.
- Import (`ingest/spool_file.rs`): the worker parses rows in Rust with `parse_batch` and `container_event` (64 MiB decompressed cap) and inserts with `async_insert=1, wait_for_async_insert=1`. `server_id` is always the certificate's node.
- Stored file ids are kept in `<data_dir>/analytics-worker/spool-ids/seen.log` (last 64 per node). At most `[analytics] worker_max_uploads` imports (default 8, range 8 to 32) run at once; one more is answered 429.
- A spooling agent sets `Heartbeat.spool` and sends no `container_logs`, `NodeMetrics.containers` or `top_processes`. Off-fleet apps keep `POST /api/events/raw` on `forge-server` as in D-141.
**Why.** After D-141 analytics load still passed through the control plane, and a container batch could be stored twice after a worker restart.
**Notes.** Delivery is at least once: a failure between two table inserts stores the written part twice. Port 55132/tcp must be reachable from nodes. The systemd unit sets `MALLOC_ARENA_MAX=2` and the live metrics ring is bounded to one hour; the 100 MB server memory target is not met at 1,000 nodes (114 MB).

## D-143 The DuckDB analytics store

**Status.** In force. Changed or extended later by D-144, D-145 and D-211.
**Decision.** `[analytics] engine = "duckdb"` runs DuckDB inside the analytics worker through a new adapter crate, `forge-analytics-duckdb`, linked only into the worker; `wiring.rs` stays the only place that chooses a store.
- Files: one DuckDB file per UTC day and table family under `<data_dir>/analytics/duckdb/<family>/YYYY-MM-DD.duckdb`. The families are `logs`, `metrics`, `processes` and `rollups` (monthly). `meta.duckdb` holds settings, each file's event-time range and the rollup bounds. Files are attached on demand and detached after 10 minutes unused.
- Rows go to the file of their ingest day, so one batch commits in one transaction per family. Queries filter on event time.
- A new port, `SpoolFileWriter` (forge-core), stores a spool file's rows with its id in the family's `spool_files` table in the same transaction, giving exactly once per table. `PerTableSpoolWriter` keeps the D-142 behaviour for ClickHouse and the memory store.
- All writes go through one writer thread with a queue of 64 commands, batching up to `ingest.max_batch_rows` (see D-144).
- The hourly job folds minute rows into hourly states (no materialized views) and drops whole files past their family's retention; there is no DELETE and no VACUUM.
- `memory_limit` comes from `memory_budget_mb`, whose default for this engine is `duckdb_memory_mb` (256). `worker_memory_limit_mb` must be at least `duckdb_memory_mb` plus 256 or the server refuses to start. Extension autoloading is off because a failed autoload crashed the process.
- Jobs `rollups`, `retention` and `compaction` are reported as `jobs` in `GET /analytics/settings`.
**Why.** The embedded engine (chDB) costs 13 to 16 % of a core and about 100 MB when idle, which is too much for an install of 2 to 5 nodes.
**Notes.** Switching engine starts with empty history. Retention counts from the ingest day. The `duckdb` dependency (MIT, features `bundled` and `json`) grows the worker binary from 6.35 MiB to 57.6 MiB. Per-search threads and memory are not supported.

## D-144 DuckDB is the default analytics engine, tuned for 100 nodes

**Status.** In force. Amends D-143.
**Decision.** `[analytics] engine` defaults to `duckdb`, and `install.sh` writes `duckdb` unless `--analytics` says otherwise; a `forge.toml` with no `engine` key moves from `off` to `duckdb`. `install.ps1` keeps `off` as its default until DuckDB is verified on Windows. The writer uses group commit with no timer (the 50 ms linger of D-143 is removed). `worker_max_uploads` is optional and defaults to 32 (`MAX_UPLOADS`) with `duckdb` and 8 otherwise. Log searches and history reads each get a separate pool sized to DuckDB's thread count, and waiting for a slot counts against the query's timeout.
**Why.** The benchmark showed DuckDB idle at 0.0 to 0.2 % of a core and about 44 MB, against chDB's 13 to 16 % and about 600 MB.
**Notes.** All three stores stay supported. Above about 100 nodes at 10 lines/s, or with heavy text searching, use chDB or ClickHouse, because DuckDB scans every row of a search window.

## D-145 Analytics hardening: once per table in ClickHouse, current certificates, agent fds

**Status.** In force. Closes open items of D-142 and D-143.
**Decision.**
- `ClickHouseSpoolWriter` (`forge-analytics/src/spool.rs`, a `SpoolFileWriter`) groups queued files (up to `ingest_max_batch_rows` rows and 256 files, no timer) into one synchronous insert per table with an `insert_deduplication_token` of `<file id>:<table>` or `g<sha256 of the node/id list>:<table>`. Migration 2 sets `non_replicated_deduplication_window = 10000` on all six tables. A failed insert is retried twice with the same token, and a bounded map (8,192 files) records which tables each file reached.
- `AnalyticsMaps.node_certs` carries each active node's `cert_serial`; the upload listener accepts only that serial.
- `forge-server` issues a fresh listener certificate at every worker start and renews it at two thirds of its 90 days with `Request::SetAgentTls` (control protocol version 2).
- Certificate serials always have bit `0x40` set in the first byte, and `forge_pki::canonical_serial` is used wherever a stored serial meets a presented one.
- The process sampler calls `sysinfo::set_open_files_limit(0)`.
- The log listener logs `EADDRNOTAVAIL` on the bridge address once and does not retry while the gateway is unchanged.
- `StackPart::prepare` adds `FORGE_LOG_URL` and `forge-node:host-gateway` to compose stack services unless set.
**Why.** With ClickHouse a failure between two table inserts stored rows twice, the worker accepted replaced certificates, and the agent held 1,100 to 1,550 open fds.
**Notes.** Remaining gap: a worker stop between two table inserts of a multi-file group can still duplicate rows. The tables now deduplicate any insert identical to a recent one. No allocator setting was adopted for the agent.

## D-146 Forge's own versions: pre-releases below the release, outdated means older (amends D-039, D-098)

**Status.** In force. Amends D-039 and D-098.
**Decision.** `forge_sdk::release::compare_release` orders Forge's own versions (server, agent, CLI): numeric core first, then a version with a pre-release suffix sorts below the same core without one; `+build` is ignored. Packages on nodes keep Debian ordering (`forge_catalog::versions`). The release list, `POST /system/update/apply` and `forge update` use it. `forge_server::agent_update_policy` holds `is_outdated`, `has_reached` and `is_ahead`; `GET /agents/versions` adds `ahead`, and an agent ahead of the server is never touched. Dev builds are stamped `<major>.<minor>.<patch+1>-dev.<yyyyMMdd.HHmmss>`.
**Why.** Under Debian ordering `1.0.0-rc-01` sorted above `1.0.0`, and "outdated means different" let a rollout downgrade an agent.

## D-147 The agent folder's MANIFEST.json names the version on offer (amends D-037, D-098)

**Status.** In force. Amends D-037 and D-098.
**Decision.** `agent_dist_dir/MANIFEST.json` holds `{version, files: {name: sha256}}`. `AgentDist::scan` keeps only listed files with a matching hash; an unreadable manifest serves nothing, and a missing one falls back to the server's version with a warning. `AgentDist::version()` is the update target everywhere, and `GET /agents/versions` adds `server`. The manifest is written by `package.sh`, by the self-updater from the signed `SHA256SUMS`, and by `scripts/dev/dist_manifest.py`. The self-updater swaps it like the binaries (`*.prev`) and records agent-folder files in `applied.json` (`dist_files`). Rollouts record `target`; a child `agent.update` fails when the version on offer no longer matches.
**Why.** The update target must be the version of the bytes actually offered, not the server's compiled-in version.
**Notes.** Signing the manifest itself is a later step.

## D-148 Typed refusals: rollouts skip nodes that cannot take an update (amends D-071)

**Status.** In force. Amends D-071.
**Decision.** `CommandResult.error_code` (proto tag 5) carries a `forge_proto::messages::RefusalCode`: `unsupported`, `busy` or `downgrade`. Today only `AgentUpdate` sets it; `executor::refusal_code` reads it and `CommandExecutor::execute_coded` keeps it. The rollout, not each child job, waits for offline nodes and skips one still offline after `[update] agent_batch_timeout_secs` (default 1800 s). A rollout's child skips a node that is not Linux, is offline, misses `deadline_ms`, or refuses as `unsupported` or `downgrade`, succeeding with `state.skip_reason`; a single update fails instead. `agent.rollout` counts skipped nodes (`state.skipped`) and carries on; any other failure still stops it.
**Why.** One node without systemd or one offline node blocked the whole fleet, and only a failure of the new release itself is evidence against it.
**Notes.** The batch waits the timeout plus 10 minutes of grace. If a whole batch was skipped, the next batch is the canary. `busy` is `Retryable`.

## D-149 Self-update capability in node facts, update verdicts, grouped Update agents dialog

**Status.** In force.
**Decision.** The helper's `Capabilities` answer adds `self_update` (`forge_proto::facts::SelfUpdateCapability {supervisor, ready, reasons, warnings, helper_version}`). The helper probes as root (`self_update::probe_host`, then pure `assess`): systemd, `curl`, writable `/usr/local/bin`, free space of at least twice the binaries, and an overlay root in a container (`ephemeral_container`, a warning only). `agent_update_policy::update_verdict` returns `will_update`, `needs_reinstall`, `offline`, `ahead`, `current` or `unknown`. `AgentUpdateOverview` on `Services` feeds `GET /agents/versions`, rollouts, single updates and automatic updates. The console's Update agents dialog groups nodes by verdict; its types live in `src/console/src/api/agentUpdates.ts`.
**Why.** Operators should see before a rollout which nodes it reaches and what to do about the rest.
**Notes.** Facts can be stale, so the verdict only selects and informs; a node named explicitly is still sent the update and may refuse (D-148). forge-proto gains a `serde` dependency.

## D-150 Crash-safe agent swap: lock, intent marker, fsync, hash idempotency, downgrade refusal (amends D-053, D-054)

**Status.** In force. Amends D-053 and D-054.
**Decision.**
- `self_update::Layout` and the `UpdateHost` trait (`SystemHost` on nodes) are the seams for `apply_in`, `confirm_in`, `rollback_in`, `watchdog_start_in` and `recover_in`.
- An `flock` on `update.lock` in the root-only state folder guards update, confirm, rollback and recovery; a second update is refused as `busy` (D-148).
- If the installed binaries already have the command's hashes, nothing is downloaded.
- `AgentUpdate.allow_downgrade` (proto tag 6, default false); without it the helper refuses an older version as `downgrade`, using `forge_sdk::release::compare_release`.
- Staging is per request (`update-staging-<ms>`). Both binaries are dry-run with `--version` under a 30 s limit.
- `update-intent.json` is written before the first rename. Each binary is written as `.new`, fsynced, hashed again, the current one hard-linked to `.prev`, then renamed. `recover_in` finishes or restores on helper start and before every update.
- Confirm happens only while no intent exists. The `await` step also requires facts naming the target (or newer) as `helper_version`; `helper_ok: false` fails the job.
**Why.** A node must never end with a helper and agent from different releases or without a working helper, and a retry must not rely on the version string.
**Notes.** The agent now depends on forge-sdk (adds `semver` only). Older agents leave `state.helper = "unverified"`.

## D-151 Release pipeline and installers for the first DuckDB release (amends D-037)

**Status.** In force. Amends D-037. Changed or extended later by D-152.
**Decision.**
- Linux release builds of both musl targets run in the `cross` `main` images (GCC 14), pinned by digest in `Cross.toml`; CI's static musl job uses the same images.
- `release.yml` has `contents: read` by default; only the `publish` job writes and sees `FORGE_RELEASES_TOKEN`. The first job checks the tag, `master` ancestry, the workspace version, and that `FORGE_RELEASE_KEY` matches `RELEASE_PUBLIC_KEY`. `check-release.sh` checks every asset and each package's `MANIFEST.json` before signing. A manual run is a dry run unless publish is ticked. Notes come from `scripts/packaging/release-notes/<tag>.md`.
- New release assets `get-forge.sh` and `get-forge.ps1` download a release, verify `SHA256SUMS.sig` with OpenSSL against the pinned key, and run the installer. `FORGE_RELEASES_URL` and `FORGE_RELEASE_PUBLIC_KEY` serve mirrors and lab keys. `get-forge.ps1` needs `openssl.exe` or `-SkipSignatureCheck`.
- `install.sh` checks the package first, opens the ports `forge.toml` configures, and gains `--uninstall` and `--purge`; its copy is kept at `/etc/forge/install.sh` (root, `0700`). `install.ps1` gains the package check, firewall rules, `-Uninstall` and `-Purge`.
- `test-install.sh` tests install, upgrade, tamper refusal and uninstall in Debian 12 and Rocky 9 containers.
**Why.** DuckDB's bundled C++ does not compile with the GCC 9.2 of the `cross` 0.2.5 musl images, and the installers had no signature check.
**Notes.** Updating the pinned images is a deliberate change. DuckDB has not been built with MSVC yet.

## D-152 CI on one shared runner: light verification, heavy releases one at a time (amends D-151)

**Status.** In force. Amends D-151. Changed or extended later by D-153.
**Decision.** `ci.yml` verifies pushes and pull requests with light, path-filtered jobs only; `full` only removes the path filter. `release.yml` does the heavy work for tags and dry runs: both musl builds, packages, signing, publishing and the website image. The installer test and benchmarks become local tools in the release checklist. The budget is about 4 vCPU and 7 GiB: light jobs use `-j 2` with `nice` and `ionice`; heavy jobs cap the `cross` container with `--memory=7g --memory-swap=7g --cpus=3`. `scripts/ci/build.sh light|heavy` takes a shared or exclusive `flock` instead of a `concurrency` group. Release builds cache `_forge-target/<target>`; `runner-hygiene.sh` deletes it past 20 GB.
**Why.** Both self-hosted runners shared one 8 vCPU, 15 GiB VM, and concurrent DuckDB musl builds were killed for lack of memory.
**Notes.** CI no longer proves the musl build or installers on every push; a release dry run and the local installer test do. Any LTO change for shipping builds is an owner decision.

## D-153 Open source under Apache-2.0, one public repository (supersedes D-131's licensing and release split, and D-152's runner setup)

**Status.** In force. Supersedes D-131's licensing and release split, and D-152's runner setup.
**Decision.** Forge is open source under the Apache License 2.0. The root `LICENSE` is the single copy, shipped in packages as `LICENSE.txt`; the Orbyn Forge Free Use License is retired. Source, releases, install scripts and issues live in the public `orbyntech/forge` repository. The release workflow publishes there with `GITHUB_TOKEN`, and the updater's default feed is `https://api.github.com/repos/orbyntech/forge/releases/latest`. CI and release builds run on GitHub-hosted runners only. Windows packages and the macOS CLI are always built. Contributions arrive as pull requests from forks into `develop`. The public repository starts from a fresh history.
**Why.** Forge is no longer developed as a commercial product, and public repositories get hosted runners for free, so the self-hosted runner setup is not needed.
**Notes.** Installs pointing at `orbyntech/forge-releases` need one last release there that moves them to the new feed. Lab machines are named `lab-a` to `lab-z` and example addresses use `192.0.2.x`.

## D-154 Cluster modes: Default and Docker Swarm (supersedes D-033)

**Status.** In force. Supersedes D-033. Changed or extended later by D-171.
**Decision.** Every cluster has a mode, `default` or `swarm`, chosen at creation and not changeable afterwards. It is stored in `clusters.mode`, added by migration `0002`; existing clusters migrate as `default`. Default clusters keep Forge's own orchestration for system services and containers. In a Swarm cluster every node runs Docker Engine and joins one Docker Swarm, which Forge inits on the first manager; Swarm schedules containers and only container services are allowed. Deployments still go through Forge, mapping its strategies onto Swarm's native update and rollback config, with blue-green and canary built from paired services behind Forge's ingress.
**Why.** Container management now needs replicas, placement, node drain and rolling updates, and Docker already does this well, so Forge drives Swarm instead of building a scheduler.
**Notes.** Converting an existing cluster to the other mode is not done yet.

## D-156 Deployment strategies on Docker Swarm

**Status.** In force.
**Decision.** Releases in a Swarm cluster use the same deployment record, events, pause, abort and approval as node rollouts, with steps from a Swarm plan (`forge_catalog::swarm_rollout`). Rolling uses the service's own update, `batch_size` tasks at a time, and Swarm rolls back on failure when `auto_rollback` is set. Recreate updates every task at once, stop first. Blue-Green runs a second Swarm service (slot `a`/`b`) on Forge-allocated ports and the edge moves all traffic once it is healthy. Canary grows the new slot step by step with a matching traffic share. Manual is refused.
**Why.** Swarm already does rolling updates well but cannot split traffic between two versions of one service, so slots and the edge's weighted routing keep one model for both cluster modes.
**Notes.** Blue-Green and Canary need a site in front of the service. Slotted and unslotted services do not switch strategies in place.

## D-157 Docker images, volumes and networks through the node's helper

**Status.** In force.
**Decision.** Each node's Docker images, volumes and networks are managed through a closed, typed operation set (`forge_catalog::docker_ops::DockerOp`) that the root helper runs over the local Engine API. Reads need `server.manage`. Changes need `docker.image.manage`, `docker.volume.manage` or `docker.network.manage`, held by administrators and operators. Pulls, pushes and prunes run as `docker.op` jobs; everything else answers at once. Every change is audited as `docker.<op>`.
**Why.** The Engine API proxy (D-125) needs an opt-in mutual-TLS endpoint that restarts dockerd; the typed set works on every node and has a smaller surface to review.
**Notes.** Driver options are never accepted because they can bind host paths. Docker's built-in networks and Forge's (`forge-*` or labelled `forge.managed`) cannot be removed, connected or pruned. Registry credentials never pass through this API. The `docker.` prefix avoids reusing the retired `network.manage` action.

## D-158 Container registries

**Status.** In force.
**Decision.** A workspace keeps container registries (`docker_hub`, `ghcr`, `gitlab`, `ecr`, `custom`) with a host, a user name and a secret sealed with the envelope under `registry:<id>`. No API answer, log, audit entry or job payload carries the secret. On pull, push or deploy, Forge matches the image's host to a registry (Docker Hub for references without one) and adds Docker's `X-Registry-Auth` to the transient signed command only: `docker.op` steps, Swarm service applies (`--with-registry-auth`) and Swarm rollouts. Managing registries needs `registry.manage` (administrators, with MFA).
**Why.** Pushes go only to registries added in Forge, so an operator cannot send an image to an arbitrary registry.
**Notes.** ECR tokens expire after 12 hours and are not refreshed automatically. Compose stacks do not use registries yet.

## D-159 Deploy webhooks

**Status.** In force. Changed or extended later by D-168 and D-288.
**Decision.** A deploy webhook is a secret URL, `POST /hooks/<token>`, that CI calls to deploy a service or a compose stack. The token (`whk_…`, 256 bits) is stored as its SHA-256. An optional sealed signature secret adds a second factor: `github` (`X-Hub-Signature-256`), `gitlab` (`X-Gitlab-Token`) or `forge` (`X-Forge-Signature` over `<timestamp>.<body>`, with `X-Forge-Timestamp` within five minutes). A delivery runs as the webhook's creator with permissions re-checked each time, never counts as MFA, and is audited as `webhook.deliver`. A delivery may pick the image tag (`?tag=` or JSON `"tag"`) only when the webhook has a tag pattern.
**Why.** CI needs one call that deploys without holding a user's token, and a single-target URL credential is narrower than a service-account token.
**Notes.** Deliveries are rate-limited per source address and per webhook. The newest 100 deliveries per webhook are kept. `GET /hooks/<token>/jobs/<id>` reports only that webhook's jobs.

## D-160 Compose app templates

**Status.** In force.
**Decision.** Forge ships compose app templates for Nginx, PostgreSQL, Redis, MariaDB, WordPress and Uptime Kuma, each with pinned images (never `latest`), health checks and named volumes. `${VAR}` placeholders are filled from the stack's `.env`, so Docker Compose does the substitution and Forge renders nothing into YAML. Secret variables left empty get a random 192-bit value and are sealed like any stack `.env`. A stack made from a template goes through the normal stack checks: policy, MFA for privileged settings, and audit.
**Why.** Letting Compose substitute from `.env` keeps templates on the existing stack path with no separate rendering.
**Notes.** Git-backed stacks are not done: they need a git fetcher and deploy keys, a new dependency and trust boundary. Until then a deploy webhook (D-159) redeploys a stack from CI.

## D-161 Address lists and API-wide rate limits

**Status.** In force.
**Decision.** `[security.access]` adds address lists: `deny` is refused everywhere, and a non-empty `allow` limits the console, API, MCP and OAuth. `webhooks_allow` and `nodes_allow` apply instead of `allow` to `/hooks/*` and to node installers and agent downloads. The server refuses to start with an `allow` list that excludes loopback or a trusted proxy. `[security.rate_limit]` is a sliding minute per client address, 1200 by default, with an IPv6 `/64` keyed as one address. One bounded limiter (`rate_limit::Windows`) serves the API limit, webhook limits, replay protection and enrollment attempts.
**Why.** Only sign-in and a few endpoints had limits, and the control plane could not be closed to unknown networks without a firewall in front.
**Notes.** A full limiter refuses newcomers instead of resetting. Agent enrollment is limited to 20 attempts per minute per address, and at most 16 agent downloads stream at once.

## D-162 New release signing key for the public repository

**Status.** In force.
**Decision.** The first public release candidate, `v0.0.1-rc-01`, is signed with a new Ed25519 release key. Its public half, `6yf7l7jBEw6u446vqWAgt7P7bqEuaY5tpbYnWPHBmbg`, replaces the earlier key in `RELEASE_PUBLIC_KEY`, `get-forge.sh`, `get-forge.ps1`, the installation guide and `.gitleaks.toml`. The private half is the `FORGE_RELEASE_KEY` Actions secret of `orbyntech/forge`, generated with `forge-server release keygen`.
**Why.** The public repository had never published a release, so no install trusted the old key and it could be swapped without a rotation release.
**Notes.** The version restarts at 0.0.1 for the public line; the earlier `v0.1.0-rc-*` tags from the private repository were dropped.

## D-163 The website moves to its own repository

**Status.** In force.
**Decision.** The website (`website/`) moves to `github.com/orbyntech/forge-website` and is hosted separately. The documentation stays in this repository under `docs/`. The website image clones this repository at a chosen ref, builds `docs/` and serves it at `/docs/`, so `forge.orbyntech.com/docs/` links keep working. The docs keep their own copy of the brand tokens (`docs/src/styles/tokens.css`). This repository's CI no longer builds the website, and releases no longer push its image.
**Why.** The website changes on a different rhythm and needs no Rust CI, release signing or review by Forge maintainers, while docs stay next to the code so a change and its docs land in one pull request.

## D-164 The repositories belong to the orbyntech organization

**Status.** In force.
**Decision.** `forge` and `forge-website` were transferred from the maintainer's personal account to the `orbyntech` GitHub organization: `github.com/orbyntech/forge` and `github.com/orbyntech/forge-website`. The compiled-in release feed (`DEFAULT_FEED`), the install scripts, the docs and the website image (`ghcr.io/orbyntech/forge-website`) use the organization's URLs. The rulesets, the `FORGE_RELEASE_KEY` secret and the release key (D-162) moved with the repository unchanged.
**Why.** The project is published by Orbyn Technologies, so its source, releases and issues belong to the organization.
**Notes.** No release had been published before the transfer, so no install points at the old feed.

## D-165 One branch: master

**Status.** In force.
**Decision.** `develop` is removed. `master` is the default and only long-lived branch: work happens on short branches cut from `master` and lands through squash-merged pull requests into `master`. CI runs on every pull request into `master` and every push to it. A tag on `master` runs the release pipeline. The branch ruleset protects `master` only: pull request and green CI required, no force pushes or deletion, and only organization admins may merge, tag or publish releases.
**Why.** With one maintainer, the round trip through `develop` added two pull requests and two CI runs per release without catching anything extra.

## D-166 Faster release builds: native Alpine builds and a prebuilt DuckDB

**Status.** In force. Amended by D-210, D-211, D-318 and D-319.
**Decision.** Both Linux release targets build natively in one pinned Alpine image set in `scripts/ci/alpine.sh`: `x86_64-unknown-linux-musl` on `ubuntu-latest` and `aarch64-unknown-linux-musl` on `ubuntu-24.04-arm`. `release.yml` no longer uses `cross`; `Cross.toml` stays for local builds. `.github/workflows/duckdb-prebuilt.yml` compiles the release dependencies in the same image and publishes them as `ghcr.io/orbyntech/forge-duckdb:<libduckdb-sys version>-<rustc version>-<target>`; the release build restores that artifact first. `[profile.release]` keeps `lto = "fat"` and `codegen-units = 1`. The `forge` CLI keeps its own cargo invocation so its keyring dependencies do not reach the server and agent.
**Why.** Compiling DuckDB's bundled C++ took 20 to 23 of about 33 minutes per Linux target, and tag builds cannot reuse GitHub caches.
**Notes.** A missing or mismatched artifact only makes the release slower. To revert, delete the restore step in `release.yml` or point the Linux matrix back at `cross`.

## D-167 Any-address control plane

**Status.** In force. Supersedes the fixed-origin rule of D-120.
**Decision.**
- `public_url` is optional and the console answers on every name and IP. A `RequestOrigin` extractor takes scheme and host from `Host`, or from the last `X-Forwarded-Host`/`X-Forwarded-Proto` of a peer in `trusted_proxies`.
- The runtime setting `server.allowed_hosts` (default `*`) is enforced as middleware; other hosts get `421`. It is edited through `/server/allowed-hosts` or `forge-server allowed-hosts`.
- WebSocket and `/mcp` `Origin` must equal the request's own origin on an allowed host, or the pinned address.
- Request-time links use the request's address. Background links use the pinned address (`server.public_address`, else `public_url`), else `server.last_admin_address`. OIDC refuses to start without a pinned address.
- Agents no longer check the host name. They accept the server only if the leaf's SubjectPublicKeyInfo SHA-256 is in their pin set (at most 8, in `/var/lib/forge-agent-pins/pins.toml`). The key is sealed in the settings table (`agent_tls.keys`); the enrollment token carries `server_key_sha256`.
- `[agent_tls] rotate_days` (365) and `grace_days` (30) control rotation. Recovery commands are `forge-server agent-key show|list|rotate` and `forge-agent pins list|add|remove|fetch`.
- The installer stages pins in `pins.enrolled.toml`, and `forge-agent-helper pin` adopts them only when no pin file exists.
**Why.** A fixed address breaks for multi-homed servers, NAT and later domains; pinning a key keeps the agent link strict while making the address irrelevant.
**Notes.** `0.0.0.0/0` and `::/0` are refused in `trusted_proxies`. With allowed hosts `*` the `Origin` checks do not protect against DNS rebinding. Existing agents keep host-name checks until they receive a pin. Without a pinned address the MCP connector endpoints answer `409 no_public_address`.

## D-168 Deploy webhooks: signed tags only, durable replay protection

**Status.** In force. Amends D-159.
**Decision.** A webhook with a signature takes the tag only from the JSON body; `?tag=` is refused with `422`, and unsigned webhooks cannot change the tag at all. Replay markers are stored in `webhook_replay_markers` (migration 0003), keyed `(webhook_id, marker)`, claimed through `WebhookRepository::claim_replay_marker` and pruned after 30 days. The marker is the SHA-256 of the GitHub body signature, the Forge signature or the GitLab event id. A store failure refuses the delivery with `503`. GitLab deliveries must carry `X-Gitlab-Event-UUID` (`400` otherwise). A webhook tag change is compensated: when the deploy fails the previous spec is put back.
**Why.** No signature covers the query string, and in-memory replay markers were lost on restart.
**Notes.** GitHub's Redeliver of an identical payload is refused. GitLab mode remains the weakest. The compensating restore can race a console edit, recorded as CODE-02 in `design/plans/code-quality.md`.

## D-169 Ingress endpoints: one list, typed features, read-only main config

**Status.** In force.
**Decision.**
- Every endpoint has an explicit placement: `{kind: nodes, server_ids}` or `{kind: cluster, cluster_id}`. The older `edges` and `cluster_id` fields are still read when `placement` is absent.
- `SiteSpec` gains typed features instead of a raw-file mode: the default rule's `kind` (proxy, balancer, redirect, static), `rules`, `redirects`, `cache`, `gzip`, `access`, ports, `hsts` and `rate_burst`. The main configuration is generated and read-only; the custom file stays the only free text, allowlisted, tested with `nginx -t` and gated by `server.command` (MFA).
- Basic auth passwords are hashed with SHA-512 crypt and never returned; agents write `/etc/nginx/forge/htpasswd/<name>` mode 0640.
- Static roots must sit inside an approved directory or service file root, and the caller needs `file.read`. A `site` command serving a static directory without the `from_endpoint` marker needs `server.command`.
- Logs go to `/var/log/nginx/forge/<name>.{access,error}.log`, read through `GET /sites/{id}/logs` (last 1000 lines or 512 KiB). `POST /sites/{id}/cache/clear` needs `proxy.manage`.
**Why.** Operators wanted a full site editor without giving up the allowlist or adding a raw-file mode that could bypass it.
**Notes.** No new Cedar actions. Older agents refuse the new fields (`deny_unknown_fields`), so edges must be updated first. Moving an endpoint between placements does not clean up its old edges.

## D-170 Object stores: Docker settings, discovery and adoption of any RustFS container, keys kept in RustFS IAM

**Status.** Withdrawn by D-180: Object Storage was removed, and a running container is adopted as a service instead.
**Decision.**
- Docker stores took container settings (`RustfsSettings`) stored in `object_store_settings` (migration 0004), with extra variables from an allowlist that excludes credentials, listen addresses, `RUSTFS_OBS_ENDPOINT` and `RUSTFS_TLS_PATH`.
- `PUT /object-stores/{id}/settings` changed release, ports, region and container settings. For Docker it kept the old container as `<name>-forge-previous`, waited up to 90 s for health and restored it on failure (explicit compensation).
- `GET /object-stores/discover` listed RustFS containers (image `rustfs/rustfs` or label `org.orbyn.forge.objstore`) on nodes where the caller holds `server.manage`. Any such container could be adopted; adopted containers were not editable and Forge never deleted named volumes.
- RustFS IAM was the source of truth for access keys, each with up to 32 grants; `object_store_keys` was a cache and audit trail with per-key drift states. While RustFS was unreachable, writes returned `503 store_unreachable`.
**Why.** Operators could not tune or upgrade Docker stores, could adopt only the App Store `rustfs` container, and Forge's view of keys could disagree with RustFS.
**Notes.** No new Cedar actions were added; `storage.manage` (MFA) and `server.manage` covered it. Bucket grants for people (D-108) were unchanged.

## D-171 Docker Swarm end to end: stacks, secrets, shared network, mesh addresses, conversion

**Status.** In force. Extends D-154. Changed or extended later by D-181.
**Decision.** Swarm clusters gain the following through the same signed `SwarmOp` set.
- Stacks: a compose stack in a Swarm cluster is deployed as one `docker stack deploy` on a manager (`swarm.stack` job). `POST /stacks/{id}/deploy` and `/down` route there. The policy is `forge_catalog::stacks::check` plus Swarm rules (`forge_catalog::swarm_stack`): `secrets:` and `configs:` must be `external`, and relative binds and `network_mode` are refused.
- Shared network: `forge-shared` is an attachable, encrypted overlay joined by stack services that publish `ports:` or set `x-forge.shared: true`.
- Secrets and configs: Docker is the record. Values go only into the signed command and are never stored. A rotation creates `<name>.v<N+1>`. Single services use `swarm.secrets`, `swarm.configs` and `swarm.secret_env: files`. Managing objects needs `swarm.manage` (administrators, MFA).
- `forge swarm addresses` suggests addresses with the Forge fabric address first; the agent sends `DataPathAddr` equal to an IP advertise address.
- `volume_create` accepts a typed NFS or CIFS share. Per-task stats come from one `TaskStats` command per node, cached for ten seconds.
- Ingress gets a target kind `swarm` that resolves to every joined swarm node.
- `POST /clusters/{id}/convert` switches Default to Swarm when every node runs Linux, no service is pinned to nodes and no stack runs per node. Swarm to Default needs every node to have left and no Swarm service left.
**Why.** Users run whole applications on Swarm, and reusing the compose policy and letting Docker hold secrets avoids a second review surface and secret store.
**Notes.** `docker stack deploy` needs the Docker CLI on managers. A CIFS password is kept by Docker in the volume's options on that node.

## D-172 Container addresses come from the node's instance block via a routed Docker bridge; no per-container WireGuard; Docker 28 minimum

**Status.** In force.
**Decision.** On every Linux member of a Default cluster whose fabric is in sync, Forge creates one Docker bridge network `forge-<iface>` on the node's instance block, with MTU 1420, bridge device `fg<first 8 chars of iface>` and `gateway_mode_ipv4=routed`. `net.ipv4.ip_forward` is persisted in `/etc/sysctl.d/90-forge-fabric.conf`. Compose services join it under the reserved key `forge-mesh` unless they set `network_mode` or `x-forge.mesh: false`. Native `container` services are connected to it as a second network unless the spec sets `"mesh": false`. The server sets `StackPart.mesh_network` only when the agent reports the fact `"mesh_network": true`.
**Why.** The mesh already routes each node's block, so a routed bridge gives every container a cluster-reachable address without changing WireGuard peers, NAT or per-container keys.
**Notes.** Docker older than 28 gives network status `unsupported`; other failures give `failed` and leave WireGuard untouched. Both are retried on **Re-sync now** and the 10-minute repair pass. Swarm clusters and Windows nodes get no container network. The helper refuses to move a network with containers attached, and `PUT /clusters/{id}/fabric` returns `restarts_containers` and `redeploy_nodes`. Converting Default to Swarm removes the network and is refused with `409` while containers are attached. There is no filtering between environments on this network.

## D-173 forge-dns: a standalone cluster DNS binary on hickory

**Status.** In force.
**Decision.** Cluster names (D-175) are served by a separate binary, `forge-dns` (`src/forge/crates/apps/forge-dns`), built on `hickory-server` and `hickory-proto` 0.26 with default features off: plain UDP and TCP only, so no TLS stack or OpenSSL enters the tree. It reads `names.json` (`forge_catalog::names::Records`), polls the file's mtime and size every 2 s, swaps the answer map whole and keeps the old map on a parse failure. Names outside the zones are forwarded to the upstreams in order (1 s each) with no cache. It runs as the systemd unit `forge-dns.service` (user `forge-dns`, only `CAP_NET_BIND_SERVICE`) on nodes and, when `[dns] listen` is set, on the server host.
**Why.** A separate process keeps a resolver bug or restart away from the agent and the server, and hickory is a maintained pure-Rust DNS server, so Forge does not own DNS parsing.
**Notes.** Until a valid file is read every query is REFUSED, so cluster names never leak upstream. There is no caching, and one more binary ships on every node.

## D-174 forge.stack.yaml and the stack.rollout job

**Status.** In force.
**Decision.** A compose stack can be described by a `forge/v1` `Stack` document (`forge_catalog::stack_doc::StackDoc`).
- It holds the name, environment, compose file (`file` or `inline`), `.env` file, placement (`nodes` or `cluster`), `network.mesh` and rollout (`order`, `healthTimeout` 10 s to 1 h). Per-environment `overrides` are limited to `placement`, `network`, `rollout` and `compose.envFile`. Unknown fields are refused with their dotted path.
- `forge stacks validate / plan / apply` send file text; the server never reads files. `POST /stacks/plan` has no side effects (audited as `stack.plan`). `POST /stacks/apply` reuses the stack create and update paths and starts a `stack.rollout` job.
- `placement.cluster` and `network.mesh: false` are appended to the compose text as a top-level `x-forge` block, which `forge_catalog::stacks::placements` reads.
- `stack.rollout` runs the per-node `stack.action` jobs `node-by-node` or `all-at-once`. Child jobs carry the idempotency key `stack.rollout:<rollout>:<node>:<op>`. A failed node fails the rollout, and nodes the revision leaves are taken down only after every node is live.
- It needs `stack.manage` on the environment and `server.manage` on each node; no new Cedar action. Swarm environments are refused (D-171).
**Why.** Deploying a stack from a repository needs its placement and rollout next to the compose file, and reusing the per-node job keeps one deploy path, policy check and audit trail.
**Notes.** CLI exit status: `0` live, `1` document or plan refused, `2` a node failed, `7` a rollout is already running, `8` the wait timed out. The helper's `docker compose up --wait-timeout` stays at 600 s; the health timeout does not reach it yet.

## D-175 Cluster names for stack services and replicas, served by forge-dns on every fabric node

**Status.** In force.
**Decision.** Inside a Default cluster's fabric, every compose stack service with a container port gets `<svc>.<stack>.<env>.<cluster>.<suffix>`, with one A record per running container that is healthy or has no health check. Every running container gets `<svc>-<n>.<stack>.<env>.<cluster>.<suffix>`, where `n` is the Compose container number. Addresses are the containers' `mesh_ip`s (D-172).
- Each Linux fabric node runs forge-dns (D-173) on its mesh address, fed by `/var/lib/forge-dns/names.json` (mode 0644 in a 0755 folder). The server host runs a second tier when `[dns] listen` is set, writing `[dns] records_file`. The hosts file stays on every node.
- The agent sends `Heartbeat.stack_states` only on change, at most every 10 s.
- forge-dns also serves SRV `_<svc>._<proto>.<name>` and PTR records.
- Containers on the cluster network get `dns: [<node mesh ip>, <[dns] listen ips>…]` unless they set `dns`, and only when the node's facts say `forge_dns: running`. `dns_search` is computed on the node.
- `HostNames` gains `records_json` (4), `zone` (5) and `upstream_forge_dns` (6).
**Why.** Container addresses change on every redeploy and scale, and a hosts file cannot carry ports, round robin or reverse names. A resolver on each node keeps lookups working when the server is down.
**Notes.** A node name wins over a service name. Native container services still resolve to the node's mesh address. A name follows a change within about 10 s plus 2 s plus the 5 s TTL. Agent self-update does not update forge-dns yet. Windows nodes and nodes outside a fabric keep the hosts file only.

## D-176 Service orchestration in native mode, step 1: a complete, typed container spec

**Status.** In force.
**Decision.** `forge_catalog::AppSpec` gains `restart_policy` (`no`, `always`, `unless-stopped`, `on-failure`), `restart_max_attempts`, `cap_add`, `cap_drop`, `ulimits`, `tmpfs`, `dns`, `sysctls`, `devices`, `init` and `networks`, with types and checks in `forge_catalog::container_opts`. The old boolean `restart` still decides when `restart_policy` is absent. New fields are left out when empty and are sent only to agents that report the `container_options` fact. Added capabilities, devices and sysctls need `stack.privileged` and join the job's `privileged_mounts` list. The API writes `services.spec` through the typed `StoredSpec`. Migration 0005 adds `services.version`; `PUT /services/{id}` with a stale `version` answers `409`.
**Why.** Later orchestration steps need every common container setting as a typed value that policy can check, and the version stops two editors from silently overwriting each other.
**Notes.** A native Service maps the policy onto systemd `Restart=`, with `StartLimitBurst=n+1` for `on-failure`. A PUT without `version` still saves. The domain `Service.spec` is still a `Value`. Extra networks must already exist on the node.

## D-177 Service orchestration in native mode, step 2: the service reconciler and node drain

**Status.** Amended by D-329.
**Decision.** A `ServiceReconciler` (`src/forge/crates/apps/forge-server/src/reconcile.rs`, ports and the `Clock` only) keeps native services in their desired state.
- Agents push native service containers (label `forge.app`) in `Heartbeat.app_states` (tag 13) on change and report the fact `app_states`.
- Migration 0006 adds `service_instances.desired` (`running`/`stopped`), `deployed_release`, `exit_code` and `servers.drained`.
- Every 15 s, an exited or dead container on an online node is started and a missing one deployed, at most once per 2 minutes; after 5 tries in 30 minutes the instance is `failed`. Drift is shown as `drifted` and never redeployed automatically.
- A node offline past `services.node_grace_secs` (default 300) or drained strands its instances. Containers with no volumes, devices or App Store env files are moved; `on_node_failure: move | alert` overrides this. Otherwise the `service-stranded` alert template fires. Systemd services are never moved.
- There is no system principal: jobs run as the principal of the instance's last job, or the reconciler audits `service.reconcile.refused`. Its own decisions are audited as `system:reconciler`.
- New action `node.drain`, `POST /servers/{id}/drain|undrain` and `forge nodes drain|undrain`. Placement skips drained nodes.
**Why.** Services recover from crashes and lost nodes without a person, while data-holding services never move silently.
**Notes.** A move is not atomic: a crash can leave a `pending` placement. Restart backoff lives in memory and resets on a server restart.

## D-178 Service orchestration in native mode, step 3: Compose / Swarm format services files

**Status.** In force.
**Decision.** A Compose or Swarm format file describes native Forge services; no `docker compose` and no Swarm run.
- Each entry under `services:` becomes one service (`forge_catalog::compose_native`), mapped onto `AppSpec`. `deploy.replicas` is a node count and `mode: global` means every eligible node. `x-forge` carries `runtime: systemd`, `listen_port`, `on_node_failure` and `mesh`. Orchestration is stored under `services.spec.orchestration` and stripped before a spec reaches a node.
- Unsupported keys are rejected by name, including `build`, `privileged`, `network_mode`, `container_name`, `links` and any unknown key. `env_file` is inlined by the CLI.
- One placer, `forge_catalog::placement::select`, also serves `forge.deploy.yaml`. Fewer eligible nodes than `replicas` is refused.
- Migration 0007 adds `services.source` (the file's top-level `name`, else `default`). An apply with `prune` (default) removes services of that source the file no longer lists.
- `plan` writes nothing. `apply` authorizes `deploy` on the environment, `server.manage` on every added node and `stack.privileged` for privileged settings, then writes services, placements and `app.action` jobs. `forge services scale` and `export` use the same code.
**Why.** It gives native mode a format people already have, while Forge keeps authorization, audit and placement.
**Notes.** An apply is not one transaction; re-applying finishes it. Rollout settings are stored but changed services deploy on all nodes at once. Secrets and configs were refused here and added in D-179.

## D-179 Service orchestration in native mode, step 3a: secrets and configs as files from the credential vault

**Status.** In force. Amended by D-181.
**Decision.** Native services mount credential vault items as read-only files.
- A service stores `secret_files` refs `{kind: secret|config, item, target, mode?, uid?, gid?}` (`forge_catalog::secret_files`); `item` is a vault item name in the service's workspace. Services files accept top-level `secrets:`/`configs:` only with `external: true` (D-171). A config is also a vault item, with default target `/<name>` and mode `0444`.
- Referencing a new item needs `authorize_item_use`: platform administrator, no API key, `secret.read` (MFA). Later deploys need only `deploy`.
- The `app.action` deploy step unseals items into `AppSpec.files`. Only agents reporting the fact `service_files: true` get the field. Swarm services refuse vault files.
- The helper writes files under `/var/lib/forge-agent/secrets/<env>/<svc>[--<slot>]/`. Containers bind-mount them read-only; native services get the folder in `FORGE_SECRETS_DIR`.
- Migration 0008 adds `services.secrets_changed_at`, set when a referenced item is rotated or renamed and cleared by a later successful deploy.
**Why.** Compose files use `secrets:` heavily, and reusing the vault keeps one secret store and one permission model.
**Notes.** Values are limited to 4096 bytes and must be text. References are by name, so renaming an item breaks them until the service is changed. Anyone who may deploy a service can redeploy the attached files.

## D-180 Object Storage removed; any running container can be adopted as a service

**Status.** In force. Withdraws D-106, D-107, D-108 and D-170.
**Decision.** Forge no longer installs, connects or manages object stores, buckets, access keys or bucket grants. Any running container can instead be adopted as a `container` Service.
- `POST /api/v1/services/adopt {environment_id, server_id, container, name?}` and `forge services adopt` send one signed `inspect` (`forge_server::service_adopt`) and map it onto the service input. It needs `deploy`, `server.manage` and `container.inspect_env` (MFA), and is audited as `service.adopt`. Host-network and `forge-app-*` containers are refused.
- Migration 0009 adds `services.adopted_from`. `AppSpec.adopted_container` carries the name until the first deploy, which replaces it with `forge-app-<env>-<svc>` and clears `adopted_from`. Agents must report `adopted_containers: true`, else 409 `agent_update_required`. The reconciler leaves an adopted service alone.
- Migration 0009 copies managed Docker object store containers into `object_store_adoptions` and drops `bucket_grants`, `object_store_keys`, `object_store_settings`, `object_store_members` and `object_stores`. `forge_server::store_upgrade` adopts them every 60 s, audited as `system:upgrade`.
- Proto tag 21 is removed and never reused. `storage.manage` and `storage.data` join `RETIRED_ACTIONS`. `storage_allow_loopback` is accepted and ignored with a warning.
**Why.** Object Storage was a second orchestrator for one product; adoption keeps existing stores running as ordinary services and works for any container.
**Notes.** Deleting a Service never deletes volumes or host paths. Command, entrypoint, capabilities, devices and health checks of an adopted container are not read. Native and connected stores are not adopted.

## D-181 Attaching vault items with an elevated API key (amends D-179 and D-171)

**Status.** In force. Amends D-179 and D-171.
**Decision.** Attaching a credential vault item to a workload accepts an elevated API key (D-097). This covers `secret_files` on `POST /services`, `PUT /services/{id}` and `POST /services/apply`, and `POST /clusters/{id}/swarm/objects` with `vault_item_id`. The rules stay platform administrator plus `secret.read` (MFA), checked against the user behind the key. `forge_server::api::vault::authorize_item_attach` holds the check. A plain API key still gets `403`, audited as a denial.
**Why.** `forge services apply` from CI failed whenever a file mounted a vault item, and attaching never returns the value to the caller.
**Notes.** `POST /vault/items/{id}/reveal` still refuses every API key. Health-check headers (D-085) and notification channel signing keys keep `authorize_item_use`. Operators can turn off `[security] allow_elevated_tokens`.

## D-182 Registry credentials on service deploys

**Status.** In force.
**Decision.** A container service deploy pulls a private image with the workspace's registry credentials (D-158). `AppAction` gains `registry_auth` (proto tag 5, string, empty means none), holding Docker's `X-Registry-Auth` for the image's host. `AppJob::registry_auth` resolves it with `RegistryService::auth_for` inside the step, for container `deploy` only. It is never in the job payload, its state, the audit log or `spec_json`. `HelperRequest::App` carries it as `RegistryAuth`, and `apps::pull` sends it. A registry refusal fails at once.
**Why.** The spec is written to disk on the node and appears in logs, so the credential travels on the command instead, and resolving it per step picks up a rotated token.
**Notes.** Anyone with `deploy` on the environment pulls with the workspace's credentials. An older agent ignores the field. There is one registry per host per workspace.

## D-183 Password recovery: server-host reset and reset links through system email

**Status.** In force.
**Decision.** There are two ways back into a local account.
- `forge-server reset-password <login> --generate | --password-stdin [--revoke-api-keys]` sets a password, ends every session, voids reset links and is audited as `auth.password.reset` by `system:forge`. Service accounts are refused.
- System email has its own SMTP settings, stored as one instance setting `email.system_smtp` with the password sealed. They are set in the console, with `forge settings system-email` or `forge-server system-email`. `PUT/DELETE /api/v1/server/system-email` needs the platform administrator role with MFA. `Notifier::send_direct` sends without a delivery record or retries.
- `POST /api/v1/auth/password-reset` always answers `202` and works in a background task. The link is `<public address>/reset-password#token=<32 random bytes>`. Only its SHA-256 is stored (`password_resets`, migration 0010). It lives 30 minutes and is taken atomically on use. Requests are limited to 3 per name and 10 per address in 15 minutes. The capability `auth.password_reset` tells the sign-in page to offer the form.
**Why.** Losing the only administrator's password locked the workspace, and separate SMTP settings let recovery survive changes to alerting.
**Notes.** An account with an authenticator app must give a current code; passkeys are not asked for. The reset does not touch MFA factors. Operators who do not want email recovery leave system email unset.

## D-184 Used authenticator codes are stored, and enrollment uses one up

**Status.** In force.
**Decision.** The last accepted authenticator time step of a user is the column `users.totp_last_step` (migration 0011), not a map in memory. `UserRepository::claim_totp_step` sets it in one `UPDATE ... WHERE totp_last_step IS NULL OR totp_last_step < $1`; if no row changes, the code is refused. `IdentityService::confirm_totp` also claims the step of the enrollment code before it stores the secret.
**Why.** The enrollment code stayed valid for sign-in for about 90 seconds, a restart forgot used codes, and the in-memory map was wrong for concurrent requests and several server processes.
**Notes.** Enrollment makes two writes that are not atomic; the step is claimed first, so a failure leaves no secret. Reusing the enrollment code gives `invalid_mfa`. The column is not reset when an authenticator is replaced.

## D-185 Log ingest keys are also kept sealed, so admins can reveal them

**Status.** In force.
**Decision.** A new log ingest key is stored as the SHA-256 of its token, which stays the only lookup for ingestion (D-128), and as the token sealed under the AAD `log-key:<id>` (`log_ingest_keys.sealed`, migration 0012). `POST /api/v1/log-keys/{id}/reveal` returns the token. It needs `secret.read` on the service's environment with fresh MFA, refuses API keys and is audited as `service.log_key.reveal`. Service secrets get `POST /api/v1/services/{id}/env/{key}/reveal`, audited as `service.env_reveal`.
**Why.** Operators need a key again later, and replacing it means touching every app that uses it.
**Notes.** This breaks "store only hashes of tokens" for this one token type. Keys made before this have no sealed copy: reveal answers 409 and they can only be replaced.

## D-186 Adopting an existing systemd unit as a native service

**Status.** In force.
**Decision.** `POST /api/v1/services/adopt` also takes `unit` (with optional `listen_port`) instead of `container`. Forge checks the unit through the agent's `service_status` command and records a `systemd` service with `adopted_from` set to the unit name. The node spec carries `AppSpec::adopted_unit` and the health policy `ApplySpec::unit`. `start`, `stop`, `restart`, `status`, `logs` and `probe` act on the unit. `deploy` and `prepare` are refused, and `remove` and `retire` release the unit without touching it. Agents must report `adopted_units`, else `409 agent_update_required`. Units named `forge-…` and units the node needs to stay reachable (such as `ssh`, `sshd`, `docker`, `systemd-…`) are refused.
**Why.** App Store packages are node-level, so a project's stack view had no databases, and health and dependencies could not see them.
**Notes.** An adopted unit never becomes Forge-managed and cannot be redeployed. The reconciler leaves it alone. No `container.inspect_env` step is needed.

## D-187 Managed log keys, injected into a service's environment on request

**Status.** In force.
**Decision.** A service with `inject_log_key: true` (`forge services create|update --inject-log-key true`) gets one ingest key that Forge makes and keeps: `log_ingest_keys.managed = 1` (migration 0013), sealed as in D-185. The deploy step (`AppJob::resolved_spec`) makes it on first use and adds `FORGE_LOG_KEY=<token>` and `OTEL_EXPORTER_OTLP_HEADERS=Authorization=Bearer%20<token>` to the signed command; a variable the service sets itself wins. A unique index (migration 0014) allows one managed key per service. Creation is audited as `service.log_key.create`. Every service also gets `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` and `OTEL_EXPORTER_OTLP_LOGS_PROTOCOL=http/protobuf` next to `FORGE_LOG_URL`.
**Why.** OpenTelemetry SDKs need only these variables to export logs. It is opt-in because it puts a credential into the service's environment.
**Notes.** Revoking the managed key rotates it, and the new one reaches nodes on the next deploy. The setting is stripped before the spec reaches a node.

## D-188 Syslog and GELF on the node, attributed by name

**Status.** In force.
**Decision.** The agent receives syslog (RFC 5424 and RFC 3164, UDP and TCP) on port 5514 and GELF (UDP and TCP) on port 12201, on the log listener's addresses only, never a wildcard. Messages carry no key and are spooled as `BodyFormat::Syslog` or `Gelf`. The analytics worker picks the service by name: syslog APP-NAME or TAG, GELF `_service` or `_forge.app`, matching `<environment>/<name>` or a bare name unique on the node. Anything else stays the node's. Event sources are `syslog` and `gelf`.
**Why.** Network devices, legacy daemons, `logger` and Docker's `gelf` log driver cannot send Forge's key. Port 5514 is used because the agent does not run as root.
**Notes.** Anything that can reach these addresses can write events into any service on that node. A message time more than 24 hours from receive time is replaced (kept as `claimed_time`). TCP frames must arrive within 30 seconds; GELF reassembly is limited to 64 KiB per message and 8 MiB per socket.

## D-189 Log files tailed by the node's helper, only inside the service's own folders

**Status.** In force.
**Decision.** A service lists up to 16 absolute paths in `log_files`, with `*` and `?` only in the file name and no `..`. The root helper reads them from the deployed spec files under `/etc/forge/apps` and follows a match only when the resolved file is inside `/srv/forge/apps/<environment>/<name>` or the host side of one of the service's bind mounts. Lines enter the container telemetry buffer as `file:<hash>` and are stored with source `file`. Files are polled every second, with at most 256 files per node and 1 MiB per file per poll. Agents report `log_files`, and a deploy that lists files needs it.
**Why.** Some apps only write files, and the path policy keeps the root helper to data the service already owns.
**Notes.** Positions are saved every 15 seconds, so a helper crash can repeat or skip that window. Reads resolve paths with `openat2` and require a regular file with one link, which needs Linux 5.6 or later; older kernels read no log files.

## D-190 Log signals: personal saved log filters

**Status.** In force.
**Decision.** A user can save the Logs page filter under a name (a "signal") and apply it later. Signals live in `log_signals` (migration 0015), unique by user and name, at most 50 per user, deleted with the user. `/api/v1/me/log-signals` lists, creates, replaces and deletes the caller's own signals. The filter is the typed struct `forge_core::log_signals::LogSignalFilter`, which refuses unknown fields and is normalized and size-checked before storage. Changes are audited as `user.log_signal.create`, `.update` and `.delete`.
**Why.** Operators filter on the same things repeatedly, and Seq's signals are the model they know.
**Notes.** Signals are personal, so no new Cedar action is needed; applying one runs an ordinary search that checks `log.read`. Shared signals and combining signals are left for later.

## D-191 Service output is collected only for services marked for it

**Status.** In force.
**Decision.** Nodes collect a service's console output and its `log_files` only when the service has `collect_logs` set (`--collect-logs`). It is off by default, stored in the service spec, and never reaches a node in a spec. The server sends the `forge.app` labels of marked services on each node in `ContainerTelemetryConfig.apps` with `per_service = true` on every heartbeat answer, and the helper follows only those. Container metrics still cover every container that is not excluded. The node's `enabled` and `exclude` settings stay as the master switch and an extra filter.
**Why.** A node can run up to 1,000 services, and collecting everything filled the analytics database with output nobody asked for.
**Notes.** Existing services start unmarked, so collection stops at the upgrade until they are marked. The list holds up to 4,096 labels per heartbeat answer. An agent older than this change keeps collecting everything.

## D-192 The cluster network never becomes a stack container's default gateway

**Status.** In force.
**Decision.** The helper attaches every stack service to the cluster container network (`forge-mesh`, D-172) with `gw_priority: -1`. A service's networks in the short list form are rewritten to the equivalent map so the option can be set. The agent's `forge-node-port` rules (D-142, D-188) accept traffic to the Docker bridge gateway on `docker0`, on Docker's user-defined bridges (`br-+`) and on the cluster container bridges (`fg+`).
**Why.** Docker sets up published ports only on the gateway network, and the routed cluster network has no NAT, so when it became the gateway Docker dropped every published port and ingress targets timed out.
**Notes.** Outbound connections from stack containers to other nodes arrive from the node's address. Compose must know `gw_priority`. Stacks pick the change up on their next deploy. Ingress still targets the node and the published port.

## D-193 A webhook may reuse an earlier MFA approval of a service's privileged settings

**Status.** In force. Changed or extended later by D-199.
**Decision.** When a deploy of a single-container service with privileged settings is authorized with `stack.privileged` in an MFA-verified session, the server records that job per node with the approver, time and a fingerprint of the whole definition except the image tag, under the settings key `service.privileged_approval.<service>.<node>`. A webhook or watched-tag (D-195) deploy may run with that job's principal and context only while the fingerprint matches and every privileged setting it needs was in the approved job's `privileged_mounts`. `GET /services/{id}/privileged-approvals` and `forge services show` list approvals. The job engine still checks `stack.privileged` at every step.
**Why.** A webhook cannot step up, so every CI deploy of a service with a host bind failed with `403 step_up_required`.
**Notes.** Only the tag may differ; any other change voids the approval. The audit names the approving job (`approved_by_jobs`). A disabled approver fails the job. Swarm services keep requiring a fresh approval. This applies the idea of D-177.

## D-194 Converting a service into a compose stack moves its variables on the server

**Status.** In force.
**Decision.** `POST /services/{id}/convert-to-stack` (`forge services convert-to-stack`) creates a compose stack from a single-container service. The compose file comes from `compose_native::compose_service` with every variable written as `${KEY}`, and the values become the stack's sealed `.env`. Nothing is deployed and the service stays. `dry_run` (`--dry-run`) creates nothing. It needs `deploy` on the service and `stack.manage`; with sealed variables it also needs `secret.read` and a session, not an API key. It is audited as `service.convert_to_stack` with variable names only.
**Why.** Moving a service with many sealed variables into a stack meant rebuilding them by hand, and a server-side conversion keeps the values away from clients.
**Notes.** Native, Swarm and vault-file services are refused. The operator deploys the stack and deletes the service separately.

## D-195 The server follows moving image tags itself

**Status.** In force. Changed or extended later by D-199.
**Decision.** `PUT /services/{id}/watch` (`forge services watch`) stores a watch per single-container service under the settings key `service.tag_watch.<service>`: interval (5 to 1,440 minutes), an optional daily UTC window and who set it. A server loop asks the registry for the tag's digest (`HEAD /v2/<repo>/manifests/<tag>`) and compares it with the digest the last successful deploy pulled. A different digest submits a deploy job per node as the person who set the watch, never twice for the same digest. An unreadable registry skips the check; `app.tag_watch.failures` is an alert subject and the template `service-tag-watch-failing` fires at three in a row.
**Why.** Following `:latest` needed a systemd timer per service with its own Docker login.
**Notes.** Only Docker Hub, `ghcr.io`, `quay.io` and registries stored in Forge are asked, over HTTPS only. Privileged settings need an approval as in D-193, else the change is held and audited (`service.tag_watch.held`). Stacks and Swarm services are not watched here (see D-197). D-199 fixes gaps in this entry.

## D-196 Stored logs can be purged

**Status.** In force.
**Decision.** `POST /logs/purge` (`forge logs purge`) deletes stored log events of one service or of the whole store, optionally only those before a time. One service needs `log.manage` on it. The whole store needs `all: true` (`--all`) and `analytics.configure` on the platform. Both need an MFA-verified session and are audited as `logs.purge`. The analytics worker answers a new `PurgeLogs` request: DuckDB deletes the rows from day files, and ClickHouse runs `ALTER TABLE app_logs DELETE` with `mutations_sync`.
**Why.** Starting the log store fresh meant stopping the agent and moving DuckDB files aside by hand.
**Notes.** The audit log is never touched. DuckDB keeps its day files and reuses the space. A ClickHouse mutation can take a while on a large table.

## D-197 A stack webhook's tag is the stack's `FORGE_TAG`

**Status.** In force.
**Decision.** A delivery to a stack webhook that carries a tag allowed by the webhook's tag pattern sets `FORGE_TAG` in the stack's sealed `.env` as a new revision, then deploys. The compose file decides which images follow it (`image: <repo>:${FORGE_TAG}`). A tag is refused when the compose file does not reference `FORGE_TAG`. A refused deploy puts the previous value back.
**Why.** A stack has many images, so a tag must say where it applies, and a variable lets the compose file choose without a Forge-specific label.
**Notes.** Each tagged delivery adds a revision, or two when it is rolled back. The tag stays in `.env`, so a later deploy keeps it.

## D-198 Single-container services may mount `/etc` folders read-only as a privileged setting

**Status.** In force.
**Decision.** A single-container service may mount a folder or file inside `/etc` read-only, for example `/etc/letsencrypt:/certs:ro`. It is a privileged setting (`stack.privileged`, MFA), even inside an approved file root. `/etc` itself, `/etc/ssh`, the shadow and sudoers files, `/etc/forge`, other system paths, the Docker sockets and Forge's folders stay refused. Adoption keeps empty secret-looking variables as plain empty variables.
**Why.** Adopting a mail server failed on its `/etc/letsencrypt` mount, while compose stacks already accept system paths as privileged.
**Notes.** This is deliberately narrower than stacks: only read-only mounts under `/etc` are allowed.

## D-199 Tag watches re-check their registry, follow their deploys and keep a credential to its registry

**Status.** In force. Amends D-195 and D-193.
**Decision.** Four gaps in D-195 are fixed. The registry allowlist is checked on every check, and an image moved to another registry holds the watch. The stored credential goes to a token realm only on the registry's own host, or `auth.docker.io` for Docker Hub. The watch follows its deploy jobs: a failed or cancelled job is retried up to three times per digest, with the idempotency key `tag-watch:<service>:<node>:<digest>:<attempt>`. A check re-reads the watch and writes only the fields it owns. Watches are checked four at a time. A privileged approval (D-193) now needs the approving deploy to have succeeded. The agent refuses a stack using `gw_priority` on Compose older than 2.33.1.
**Why.** Without these, a watch could query any HTTPS host, leak the credential to a foreign realm, never retry a failed deploy, or restore a watch an operator removed.
**Notes.** Settings have no compare-and-set, so the write race is narrowed, not closed.

## D-200 Compose stacks use Forge's registry credentials, adopted services follow their container, a domain belongs to one site

**Status.** In force.
**Decision.** A stack deploy and a stack `pull` carry, in the signed `StackOp`, the `X-Registry-Auth` of each Forge registry serving one of the node part's images, resolved at dispatch and never stored in the job. The helper writes them into a fresh `config.json` (0600) under `/run/forge-stack-auth` (0700), sets `DOCKER_CONFIG` for that one command and removes the folder. The agent's container-state push lists every container with its `name`, and the reconciler records an adopted service's instance state from it without restarting or redeploying it. Saving a site whose domain another site of the workspace lists is refused with `409 domain_taken`.
**Why.** Stacks pulled with whatever root's Docker config held, a stop outside Forge never showed on an adopted service, and two sites on one host fight over the edge configuration.
**Notes.** An older helper receiving credentials refuses the command and must be updated. D-203 moves the domain check into the database.

## D-201 Compose stacks can watch their image tags

**Status.** In force.
**Decision.** `PUT /stacks/{id}/watch` (`forge stacks watch`) stores a watch per stack under `stack.tag_watch.<stack>`, using the same `Watch` object, loop, registry allowlist, token realm rule, failure counting and deploy following as service watches (D-195, D-199). A check reads the images of the latest revision with the `.env` applied and compares one combined fingerprint (`sha256` of the sorted `image digest` lines). A change submits a `stack.action` deploy with `pull` per node, as the person who set the watch, keyed `stack-tag-watch:<stack>:<node>:<fingerprint>:<attempt>`.
**Why.** Stacks could follow a tag only through a webhook, so a registry without webhooks needed a manual deploy.
**Notes.** The watch does not pick new tags for `FORGE_TAG`; it follows the digest of the current value (D-197). A privileged stack is held and audited, because D-193 approvals are per service. Swarm stacks are not watched.

## D-202 The CLI keeps a local, redacted command history

**Status.** In force.
**Decision.** `forge` records every invocation locally: start time, directory, argv, exit code, duration, context, server, and stdout and stderr capped at 1 MiB per entry. Entries go to one JSON-lines file per UTC day in the per-user data directory (`$XDG_DATA_HOME/forge/history`, `%LOCALAPPDATA%\forge\history`, `~/Library/Application Support/forge/history`; directory `0700`, files `0600`), and files older than 7 days are deleted. Redaction runs before the write and covers secret-named flags, Forge tokens (`fk_`, `flk_`, `whk_`), bearer tokens, JWTs and secret-named fields; stdin is never captured. `FORGE_HISTORY=off` and `--no-history` opt out. `forge history --html --tail` serves a page on `127.0.0.1` with a random port and a per-run path token.
**Why.** Operators wanted to find earlier command output, and keeping it local and redacted avoids a new place where secrets leave the machine.
**Notes.** Raw interactive streams are not recorded. A secret under an ordinary name is stored as printed. Commands that print a secret keep no output. `FORGE_HISTORY_MAX_MB` (default 100 MiB) caps the total size.

## D-203 Site domains are unique per workspace in the database

**Status.** In force.
**Decision.** A `site_domains` table (`workspace_id`, lower-case `domain` without a trailing dot, `site_id`) with a unique index on `(workspace_id, domain)` is written in the same transaction as the site on create and update (`save_site_claiming`). A clash leaves nothing written and answers `409 domain_taken`. At startup every existing site claims its domains; an older conflict is logged, and the site that lost keeps saving with the domains it already had.
**Why.** The earlier list-then-write check raced between two saves, and an in-process lock would not hold for several control-plane processes.
**Notes.** Status-only writes (`put_site`) do not touch the table. Earlier duplicates are reported, not repaired.

## D-204 Tag watches deploy the digests they read; watch loops are split

**Status.** In force.
**Decision.** A tag-watch deploy carries the digests its check read. A stack job gets `pins` (interpolated image to digest) and each node's compose part runs `image:tag@digest`; a service job gets `pinned_digest`. Older jobs without them deploy the tags as before. Service and stack watches run as two loops on one task, each sleeping a minute between passes, sharing one registry client limited to 6 lookups in flight; a stack's lookups have a 120 s deadline. Before submitting deploys a check re-reads the watch and deploys nothing when it was turned off or set again.
**Why.** Pulling the tag let a moving tag deploy something the check never saw and let nodes differ, and one loop let a slow stack delay every service watch.
**Notes.** The re-read narrows but does not close the window. Partial multi-node submission relies on idempotency keys and the next pass.

## D-205 Stack nodes record their deployed images; adopted containers are tracked by id

**Status.** In force.
**Decision.** A stack deploy stores the resolved images of each node's part in `stack_nodes.images` (JSON, overwritten per deploy, `NULL` before). A service pull uses them instead of re-reading the revision with the current `.env`; rows without them fall back to that. An adopted service records its container id in `services.adopted_id` from the node's pushes, matches by id before name, and records and logs a new id when the container under that name was replaced. `AppStates.names` tells the server that an agent's push lists every container, so an empty push marks an adopted container missing.
**Why.** The `.env` can change after a deploy, so the deployed images are a fact of the deploy, not of the revision, and the short image list holds no secrets.

## D-206 One batched runtime read per node for the console

**Status.** In force.
**Decision.** The container operation `runtime` returns addresses, CPU and memory for up to 100 containers in one job, using one Docker container list and at most 8 stats reads at once on the node. The node services panel uses it instead of an inspect and a stats request per row. It polls every 15 s only while the panel is on screen and the tab is visible, and keeps answers for 10 s. The panel is split into `components/node/services/`.
**Why.** Per-row requests made one agent job per container every 15 s.

## D-207 The decision log holds short entries; the full text of D-001 to D-206 is archived

**Status.** In force.
**Decision.** `DECISIONS.md` holds one short entry per decision: **Status**, **Decision**, **Why** and optional **Notes**, about 100 words. Entries D-001 to D-206 were condensed to this form, and their full original text is kept word for word in `design/decisions/archive-2026-12.md`. Numbers and titles did not change. A decision that changes is a new entry, and the old entry's status names it. Background, measurements and rejected options go in the pull request or under `design/`.
**Why.** The log had grown to 457 KB, too long to read before a change, while code comments cite entries by number in about 460 files and need them to stay findable.
**Notes.** The short entries were condensed from the originals and may omit detail. Where the two differ, the archive is what was decided at the time.

## D-208 Feature logic moves out of `forge-server` into service crates

**Status.** In force. The move paused on 2026-12-09 before it was finished: `design/plans/refactor-plan.md` lists what moved and what is left; new work must not add feature logic to `forge-server`.
**Decision.** `forge-server` keeps the HTTP API, the agent hub, configuration, start-up and the composition root `state.rs`. Feature logic moves into crates under `crates/services/`, one per product area: new `forge-workloads`, `forge-stacks`, `forge-ingress`, `forge-nodes`, `forge-remote` and `forge-telemetry`, while `forge-identity`, `forge-health` and `forge-alerts` take in the server modules of their areas. A service crate depends on `forge-core` ports only. Three enablers come first: a port for commands to nodes, job handlers registered from their feature crate, and per-feature state in place of the single `Services` struct. `ARCHITECTURE.md` section 7 has the map.
**Why.** The crate layering of D-001 holds, but most feature logic sits in one 3.5 MB crate together with the concrete store, so the rule that handlers do not touch the store depends on review: handlers call it in 51 files. In a service crate the compiler enforces it, and an edit rebuilds one feature instead of the whole server.
**Notes.** Processes, trust boundaries, the wire protocol, the REST API and the schema do not change. S1 (2026-12-06, `crate_map.py` on `019d02d`): the groups reference each other in 63 places. `forge-workloads` and `forge-stacks` stay two crates as the working choice, with 24 references between them (13 and 11) once Swarm cluster membership (`swarm.rs`: join, leave, drain, tokens) moves to `forge-nodes`. They reach each other through four ports: image pinning, the port-conflict check, registry access and Swarm cluster access. S11 confirms the boundary.

## D-209 Dependency checks run daily on `master`, and on pull requests only when dependency files change

**Status.** In force.
**Decision.** `cargo deny check` and `cargo audit` run once a day against `master` in `.github/workflows/supply-chain.yml`, which opens or comments on an issue when they fail. In `ci.yml` they run only when a change touches `Cargo.lock`, a `Cargo.toml`, `deny.toml` or `.cargo/audit.toml`, even on otherwise full runs, or on a manual run with **full**.
**Why.** A new advisory or a yanked crate failed every open pull request, whatever it changed (step B4 of the refactor plan).
**Notes.** A pull request that does not touch dependencies can merge while `master` has an open advisory; the daily issue tracks it.

## D-210 The prebuilt DuckDB artifact also holds the CLI's dependencies

**Status.** In force. Amends D-166. Amended by D-318.
**Decision.** `duckdb-prebuilt.yml` runs both release cargo commands of `scripts/ci/alpine.sh build`: the server, agent and services, then `forge-cli`. The packed artifact keeps every dependency of both, so a Linux release build of the CLI compiles workspace crates only. The CLI keeps its own cargo invocation (D-166).
**Why.** The CLI build recompiled about 100 dependencies missing from the artifact, 7.5 of the 29 minutes of the v0.0.3-rc-04 `x86_64-unknown-linux-musl` build (refactor plan step B1).
**Notes.** The artifact and the prebuilt run grow by the CLI's dependencies. The Windows CLI build does not use the artifact. Verified in release dry run 47089016337: the x86_64 CLI build compiled forge-* crates only and took 3 min 52 s.

## D-211 DuckDB's C++ is cached with sccache outside releases

**Status.** In force. Amends D-143 and D-166.
**Decision.** Every build keeps the `bundled` and `json` features. Outside releases, the C/C++ that build scripts compile goes through sccache: locally through the user-level `rustc-wrapper = "sccache"`, which the `cc` crate also uses, and in CI's Linux jobs through `CC`/`CXX = sccache …` with the GitHub Actions cache. Releases are unchanged (D-166).
**Why.** Linking the official libduckdb was possible, but its linux-amd64 build needs an x86-64-v3 CPU, and downloading it adds four build crates. With sccache, a clean `dev` build of `forge-analytics-duckdb` fell from 476 s to 83 s.
**Notes.** The cache is per profile and checkout path. A machine compiles DuckDB once.

## D-212 Releases keep fat LTO (thin LTO measured)

**Status.** Decided: keep fat LTO (2026-12-04, maintainer).
**Decision.** The release profile stays `lto = "fat"`. One clean build of each at `1f3c051` (no sccache, 16 threads): thin LTO builds the five release packages in 26 min 49 s against 31 min 20 s (−14 %). Binaries grow 0.7–7 %: `forge-server` 49.3 → 51.4 MB, `forge-agent` 10.6 → 11.0 MB. `fleet-sim` with 20 agents shows no slowdown (API p50 14.4 vs 14.3 ms).
**Why.** Refactor step B6: with DuckDB prebuilt, LTO is the release critical path. The runtime evidence covers 20 agents only, too few to trade runtime for build time.
**Notes.** `fleet-sim` cannot run 50 or 1,000 agents: enrollment allows 20 a minute per address. Revisit once `fleet-sim` can run 50 and 1,000 agents again. Full figures in `design/plans/refactor-plan.md`, B6. Since 2026-12-05 it can (D-213, #177, #180): 50, 500 and 1,000 agents complete on Linux, figures in `src/forge/BENCHMARKS.md`. The decision is unchanged until thin LTO is measured at those sizes.

## D-213 The enrollment limit per address is a config-file setting

**Status.** In force.
**Decision.** `[security.rate_limit] enroll_per_minute` sets the enrollment attempts allowed per client address per minute. The default stays 20 and the floor is 5. It is read from the config file only: no environment variable, API, console or CLI changes it. The server logs a warning at start-up when it is above 20.
**Why.** The limit slows guessing of enrollment tokens. `fleet-sim` enrolls every agent from 127.0.0.1, so it could not run 50 or 1,000 agents (D-212).
**Notes.** `fleet-sim` sets it in the config file it writes for its own server.

## D-214 An idle heartbeat is held for a random 80–100 % of `heartbeat_hold_secs`

**Status.** In force.
**Decision.** The hub draws each idle hold at random between four fifths of `heartbeat_hold_secs` and all of it, 20 to 25 s by default (`agent_hub/hold.rs`). The longest hold is unchanged, so the agent's 90 s request timeout, `offline_after_secs` (90 s), the hub's "linked" window and observation freshness, which all derive from the maximum, are unaffected. No wire or agent change.
**Why.** A push to every node (the names sync, a server restart) ends all held polls together; with a fixed hold the fleet then polled in step, and at 1,000 agents the server took every heartbeat in the same second, peaking at 340 % CPU every 25 s.
**Notes.** Agent-side spreading (a short random wait after a command, a wider first reconnect) needs an agent release; see `design/plans/code-quality.md`.

## D-215 Node revoke and remove take an inline authenticator code from any credential; service accounts need an elevated token

**Status.** In force (2026-12-07, maintainer).
**Decision.** `POST /servers/{id}/revoke` and `DELETE /servers/{id}` take the hostname and, from a caller with an authenticator, a fresh `totp_code` in the body, whatever the credential: console session, bearer token or API key. The code shares the person's step-up throttle. `POST /auth/step-up` refuses API keys: it upgrades a session, and a key cannot hold a session's MFA; keys get it only by being elevated (D-097). A service account has no authenticator, so where MFA is required its token must be elevated (#231).
**Why.** The inline code confirms the one destructive action without a session upgrade, so automation run by a person can still revoke.
**Notes.** Amended 2026-12-08 (maintainer): where MFA is required, a person with no authenticator is refused (`step_up_required`, audited) unless the session verified a passkey, as for the other MFA-guarded actions. Where MFA is not required, the hostname is the whole confirmation. A passkey-verified session passes without a fresh code: the rule every MFA-guarded action uses (maintainer, 2026-12-08). Turning MFA on leaves elevated keys made while it was off working; administrators review them (MFA guide). Both are product follow-ups in `design/plans/code-quality.md`.

## D-216 REST bodies shared by the server and the CLI live in `forge-api-types`

**Status.** In force (2026-12-08, maintainer).
**Decision.** `crates/protocol/forge-api-types` holds the REST API's request and response structs: serde, plus `schemars::JsonSchema` behind a `schema` feature that only `forge-server` enables. No logic, no I/O, no dependency on `forge-store`, `axum` or `forge-server`. The CLI uses the same structs instead of its own copies; each type moves with a test that pins its JSON first.
**Why.** R3 asks for one definition per body. D-077 keeps schemars out of `forge-core`, so the shared types needed a crate of their own.
**Notes.** Handlers name a shared type as `forge_api_types::<module>::T`, so `build_routes.rs` gives it a schema.
Amended in the refactor: forge-api-types may use forge-core's id and value types; schemars stays behind the `schema` feature.

## D-217 A service crate may depend on a lower service crate

**Status.** In force (2026-12-09, refactor S9).
**Decision.** Besides `forge-core` ports, a service crate may use a service crate below it in a fixed order: `forge-telemetry` and `forge-remote`, then `forge-nodes`, then `forge-workloads` and `forge-stacks`. Never upwards, never in a cycle, and never an adapter or `forge-server`.
**Why.** The node command helpers (`NodeRpc`, `NodeOps`) need `forge-proto` and `forge-jobs`, which `forge-core` must not take. The workloads and stacks jobs use them too; a shared crate for two types would add a crate without removing a dependency.
**Notes.** S6 and S9 already depend this way. Revisit if the order ever needs an exception.
Amended in S9: the bottom tier also holds `forge-identity` and `forge-ingress` (neither depends on another service crate), so `forge-nodes` may use them.

## D-280 The console's linter runs from its own package, `src/console/lint`

**Status.** In force.
**Decision.** `npm run lint` runs ESLint 10 with typescript-eslint, `eslint-plugin-react-hooks` and `globals` (all MIT) from `src/console/lint/`, which has its own `package.json`, lock file and TypeScript 6. It also runs `lint/unused-exports.mjs`, which fails on a new export no module imports, against a baseline that only shrinks.
**Why.** typescript-eslint needs TypeScript 6 or older, and the console builds with TypeScript 7, which has no JavaScript API. oxlint and knip were tried first; their prebuilt binaries need AVX2, so they cannot run on every developer machine.
**Notes.** React Compiler rules of the hooks plugin are off for now; they flag the effects U4 and U7 remove.

## D-281 Console unit tests run with Vitest in Node

**Status.** In force.
**Decision.** `npm test` in `src/console` runs Vitest (MIT), a dev dependency that reuses the Vite config. Tests are `*.test.ts` files next to the code and run in Node, with no DOM library: they cover pure logic, and stub `fetch`, `document` or `WebSocket` where the code touches them.
**Why.** Vitest shares the build's transform, so tests need no second toolchain. A DOM environment (jsdom) and browser smoke tests wait until a test needs them.

## D-282 Audit entries record the client address; retries make new jobs and deliveries

**Status.** In force.
**Decision.** An audit entry written for an API request carries `source_ip`: the TCP peer, or the forwarded client behind a `trusted_proxies` peer (migration 0019). The hash covers it only when present, so older entries verify unchanged. `POST /jobs/{id}/retry` (`job.retry`) and `POST /notification-deliveries/{id}/retry` queue a new job or delivery copied from a failed one; the original stays as history.
**Why.** The console's audit page shows where a change came from. A job's lease, steps and attempts, and a delivery's attempt numbers and dedupe key, make resetting a row in place unsafe after a crash; a new row keeps every step idempotent.

## D-283 Session list ids are derived; disabling a person deletes their API keys

**Status.** In force.
**Decision.** `GET /me/sessions` shows each session by the first 24 hex characters of SHA-256 over a label and the stored session hash, never the token or the hash; `DELETE /me/sessions/{id}` matches only the caller's sessions. Session use (time, user agent, client address) is written at most once a minute per session (migration 0020). Disabling a person (`PATCH /users/{id}`) ends their sessions and deletes their API keys, as for service accounts. An environment's `auto_deploy` is stored and shown only; no pipeline reads it yet.
**Why.** An id that is not a credential can be shown and logged safely. A throttled write keeps the request path cheap. Deleting keys means re-enabling an account never revives a forgotten key.

## D-284 Disabled principals are denied in the policy engine; only some job kinds can be retried

**Status.** In force.
**Decision.** `PolicyEngine` keeps the disabled users and each service account's owner in memory (loaded at start-up, updated by disable, enable and delete) and denies every decision for a disabled or deleted user, and for a service account whose owner is one, before any policy runs. Disabling also cancels the user's queued and running jobs and revokes the SFTP grants they own. `JobHandler::retryable` defaults to `false`; only kinds safe to re-run as stored opt in. Retries are limited to 7 days, and someone else's job needs `workspace.manage`.
**Why.** Grants, jobs and plugins act as their principal through Cedar alone, so the denial must live where every check passes, without a query per check. Kinds guarded where they start would skip those checks on a replay.

## D-285 The MFA requirement can be switched at runtime

**Status.** In force. Amends D-064.
**Decision.** A platform admin switches "require MFA for protected actions" in the console (`PUT /api/v1/server/mfa`, `system.update` on the platform plus MFA). The value is stored as `server.require_mfa` and, while set, overrides `[security] require_mfa` and `FORGE_REQUIRE_MFA`. It is read live from one `forge_identity::mfa_policy::MfaPolicy`. Turning it on is refused while the caller has no factor. `forge-server mfa on|off` edits `forge.toml` and leaves a marker; the server clears the stored value at its next start.
**Why.** Operators asked to change the policy without shell access. The enrolment check prevents lock-out; the marker lets a root command override the console without writing the database.

## D-286 Every deploy appears in the deployments feed

**Status.** In force.
**Decision.** Deploys that are not release rollouts (manual or webhook service deploys, stack deploys, tag-watch redeploys) are recorded as deploy runs (`deploy_runs`, `deploy_run_jobs`, migration 0021) by the `forge-deploy-log` service. The feed and stats read rollouts and runs in one `UNION ALL` query; each row has a `source` (`release`, `manual`, `webhook`, `stack`, `tag_watch`). A run's status is derived from its jobs at read time, never stored.
**Why.** Overview counted only release rollouts, so most deploys were invisible. Deriving status needs no follower loop; a separate table leaves release locking and resume untouched.
**Notes.** A failed record is logged, not returned, because the jobs already run.

## D-287 CLI deletes need the name typed at a terminal

**Status.** In force.
**Decision.** Every CLI delete, remove, revoke, purge, prune and leave (and `forge api` DELETE, `dns suffix reset`, `contexts remove`) asks the person to retype the resource's name, or its id or a scope word when it has none. The answer is read from the controlling terminal, never stdin. `--yes` is accepted but ignored with a notice; with no terminal the command refuses (`confirmation_needs_terminal`). Other mutations keep `--yes`.
**Why.** Deletes need a person's agreement, not a piped answer or a habitual flag. A program driving the terminal can still type the name; console approval is the stronger guard.

## D-288 A webhook can run as a service account

**Status.** In force. Amends D-159.
**Decision.** A webhook may name a service account (`run_as`, migration 0022) or have Forge create one owned by the caller, holding the built-in Developer profile only at the target: the service, or the stack's environment, since stacks have no scope of their own. Choosing an account needs `access.manage`; creating one also needs `user.manage` at that scope, MFA and no escalation. Deliveries act as the account; the audit keeps `via.webhook` and `via.created_by`.
**Why.** The audit log separates automation from people, and deploys keep working when a person leaves.
**Notes.** Account creation compensates (the account is disabled on failure).

## D-289 Viewer is the display name of the `customer` role

**Status.** In force.
**Decision.** The console, CLI help and docs call the read-only role **Viewer**. The stored and Cedar id stays `customer`; `viewer` is accepted on input (serde alias, `Role::from_str`, and the CLI sends `customer`).
**Why.** Two names for one role confused people, and renaming the id would mean migrating bindings, Cedar templates and API clients.

## D-290 Workspace-scoped audit view in the console

**Status.** In force.
**Decision.** `GET /me/capabilities` sets `audit_view` for `audit.read` on the platform or on a workspace's audit log, and adds `audit_platform`. Without platform access the console sends `?workspace=` on the audit list, histogram, actions and export, and disables chain verification.
**Why.** Workspace Auditors and Admins hold `audit.read` but could not open the page. The hash chain links entries from every workspace, so verifying it stays platform-only.

## D-291 An access-profile assignment counts as reaching the workspace

**Status.** In force.
**Decision.** A user reaches a workspace through a role binding or an unexpired access-profile assignment (direct or through a group) on the platform, the workspace or anything inside it. `forge_identity::console_access::WorkspaceReach` is the one check; the names, clusters, sites, certificates and service-ports lists use it, and console capabilities count the actions of the latest revision of each active assigned profile. The CLI names users by login and the server looks them up, so a workspace Admin can run `forge access grant` and `effective` without `GET /users`.
**Why.** Profile-only users were treated as strangers, and workspace Admins got 403 from platform-only lookups.
**Notes.** Each list still filters rows by `view`. `/access/effective` checks permission before revealing whether a login exists.

## D-292 A Swarm service cannot publish a port on one address

**Status.** In force.
**Decision.** Saving or deploying a container service in a Swarm cluster refuses a port entry with a host address (`127.0.0.1:8080:80`). `0.0.0.0` is accepted, as it means every address. On other nodes one container port may be published on several addresses and host ports; entries that share a host port share a deployment slot port.
**Why.** Swarm has no per-address publishing. The address was dropped silently, so a port meant for loopback opened on every address of the nodes.
**Notes.** Existing services keep running; their next save or deploy is refused until the address is removed. Compose stacks on Swarm are not checked.

## D-293 A changed machine hostname is shown, and a person accepts it

**Status.** In force. Extends D-025.
**Decision.** When a node's facts report another hostname than the stored one, node reads carry `reported_hostname`, and the console and `forge nodes list` say so. `PUT /servers/{id}/hostname` (`server.manage`, audited as `server.hostname.accept`) stores it, only when it equals the reported name and no other node of the workspace has it.
**Why.** The hostname confirms a revoke, and stacks and tunnels find a node by it. Following a node's own claim would let a node take another one's name.
**Notes.** The display name and the DNS label stay (D-084). Nodes enrolled with `--hostname` show the notice too.

## D-294 Applying a site warns about outside certificates it can stop from renewing

**Status.** In force. Extends D-022.
**Decision.** On apply, the node helper reads certbot's `webroot_map` entries in `/etc/letsencrypt/renewal` and returns a warning for each certificate that renews one of the site's domains through a webroot other than Forge's. The server keeps the warnings in `edge_status`; the console and CLI show them. The apply still succeeds.
**Why.** The site's port 80 block takes over those challenges, and the failure would show only weeks later.
**Notes.** Only the webroot method is checked, and only for sites on port 80.

## D-295 An agent update refreshes forge-dns where it is installed

**Status.** In force. Extends D-052, D-053 and D-173.
**Decision.** The signed `AgentUpdate` command also carries the SHA-256 of `forge-dns` (`dns_sha256`). The node's helper puts it through the same download, check, dry run, swap and rollback as the agent and helper, and restarts the unit only if it runs. A node without forge-dns does not get it. The server's self-update takes every binary handed to nodes.
**Why.** Nodes kept the forge-dns they were installed with, whatever version the agent reached.
**Notes.** The helper already on the node carries out the update, so it first takes effect on the update after the one to 0.0.8. A bad forge-dns build stops the whole update.

## D-296 A service acts only on a container Forge deployed for it

**Status.** In force. Extends D-111 and D-180.
**Decision.** Before the node's helper replaces, starts, stops, removes, probes or reads a service's container, it inspects the container of that name. It goes on only if the labels `forge.app` and `forge.slot` both match the service and slot, and removes it by id. Otherwise a deploy fails before anything is pulled or stopped, and a removal leaves the container alone. An adopted container is used by its recorded name. Compose stacks may not set `forge.slot` or `forge.release`.
**Why.** Environment `a-b` with service `c` and environment `a` with service `b-c` share a container name, so deploying one deleted the other's container.
**Notes.** `forge.app` alone proves nothing: people set it to attribute logs. Every release has written all three labels.

## D-297 Admins query the analytics store with SQL

**Status.** In force. Extends D-141 and D-143.
**Decision.** `analytics.query`, held by Admin and Platform admin, shows the store's sizes and runs one `SELECT` or `DELETE` in the engine's own dialect. A `DELETE` is counted first and needs a confirmation. Running needs an MFA-verified session and is audited with its SQL. Saved queries live in the operational database and are shared.
**Why.** Retention cannot remove selected rows, and the DuckDB files are locked while the worker runs.
**Notes.** The engine is the boundary, not the parser: DuckDB runs with external access off and may open only its own folder, and ClickHouse reads run with `readonly=1`. Minutes are rolled up before they are deleted, so the hourly history stays right. Log exports (text, TSV, Parquet) are written by the engine and passed on in 256 KiB chunks; DuckDB writes under its folder with the `parquet` feature of the bundled crate, worker only.

## D-298 Adopted systemd units are checked and followed like deployed ones

**Status.** In force. Extends D-085, D-177 and D-186.
**Decision.** An adopted unit's first health policy creates its descriptor on the node. The agent sends the adopted units it checks with their state (`Heartbeat.unit_states`); the server records the state and sends the policy of any unit missing from the list. For alerts, a systemd service that is stopped while Forge wants it running counts as `failed`. A probe without a host connects to the address the container's port is published on.
**Why.** Only a deploy wrote a descriptor, and an adopted unit is never deployed: its health stayed unknown, its state stayed as adopted, and no alert could fire.
**Notes.** The list backfills units adopted by older versions once the agent is updated. Vault headers still go only to loopback or over verified HTTPS.

## D-299 The console's name and logo are a public server setting

**Status.** Amended by D-305. Extends D-120.
**Decision.** A platform administrator sets the app name, tagline, browser title, sign-in message and logo under **Settings → Branding**, with MFA like every server setting. They are one runtime setting (`server.branding`), kept in memory. Reading them needs no sign-in. The server writes the title and icon into the page itself, so a tab shows them before any script runs.
**Why.** Teams that run Forge for others want their own name on it, on the sign-in page too.
**Notes.** The logo is served from its own URL with a `sandbox` content security policy, because an uploaded SVG could otherwise run scripts on the console's origin. Emails, the CLI and the version line keep the Forge name.

## D-300 The scope of `view` decides which console pages open

**Status.** In force.
**Decision.** The console no longer gates its pages on `view` at any scope. Service pages need `view` on a service or wider, project pages on an environment or wider, and cluster pages on a node, a cluster or wider. Logs needs `log.read`. Jobs needs more than read access to single services. Approvals shows once the user has an AI connector or a request. A user whose only page is Logs starts there.
**Why.** Someone allowed to read one service's logs saw eleven menu entries, most of them empty.
**Notes.** The flags are hints, as before: every endpoint authorizes each request. A node assigned to an environment is visible through it, so it opens Nodes and Docker for that environment's members.

## D-301 A passkey, once set up, is needed to sign in

**Status.** Amended by D-306. Extends D-064 and D-285.
**Decision.** An account with a passkey cannot sign in with a password alone or with a password and a code, and cannot finish a password reset that way: both answer `passkey_required`. Step-up in an open session still takes either factor, because the CLI can only ask for a code. A person who lost their passkeys is helped by an administrator or `forge-server reset-mfa`.
**Why.** An account is as strong as its weakest way in, and a password with a code can be phished.
**Notes.** The rule holds whether or not the server requires MFA: having a passkey is the user's own choice. Passkeys belong to one host name, so people who use several add one on each, from sessions opened there before the first passkey.

## D-302 An approval remembers whether a second factor was verified

**Status.** In force. Extends D-285.
**Decision.** The approval of a service's privileged settings records whether its session had verified a factor. While MFA is required, webhooks, tag watches and the service reconciler reuse only verified approvals, and the reconciler deploys privileged settings only as approved; a move takes the approval along. Approvals from before this change count as unverified. An automatic redeploy's audit entry names the approving jobs.
**Why.** An approval given while MFA was off kept working after it was turned on.
**Notes.** Jobs already queued, restarts and certificate renewals keep the MFA state they were submitted with. Downgrading them would stop running services; the MFA guide lists them for review.

## D-303 Signed checkpoints of the audit log outside the database

**Status.** In force.
**Decision.** Every hour the server signs the newest entry's number and hash into a file in the data directory, and into a second folder if `[audit] checkpoint_dir` names one. Verification expects that entry in the log. On a mismatch, or a line the audit key did not sign, no further checkpoint is written, and platform administrators are told by mail and audit entry; the same goes for a copy that fails. A missing audit key stops the start when there are entries or checkpoints.
**Why.** A hash chain without its newest entries is still valid, and a silently replaced key hid that old entries could not be verified.
**Notes.** The second folder is never created, so an unmounted share is noticed. `forge-server audit accept` and `audit new-key` cover a restored backup and a lost key: they append a signed `restart` checkpoint, so the files can be append-only.

## D-304 Emails show times in a set time zone and in UTC

**Status.** In force. Extends D-119 and D-120.
**Decision.** A platform administrator sets one IANA time zone for the server (`server.timezone`, UTC by default). Emails write each time in it, with its name and offset, followed by UTC. Services write times through the `ShownTime` port. The zone data is compiled in (`jiff`, MIT or Unlicense, already in the lockfile).
**Why.** People had to convert the times in alert mails, and an offset alone does not follow daylight saving.
**Notes.** Webhook payloads, the API and logs keep epoch milliseconds or UTC. The console uses each browser's own zone.

## D-305 Emails carry the administrator's name and logo

**Status.** In force. Amends D-299; extends D-119.
**Decision.** Every email uses the app name and logo from **Settings → Branding**, read through the `MailBranding` port for each message. The console stores a square PNG of the logo beside it, attached inline as Forge's own mark is. Without a picture that mail clients show, the email has the name only. Reset links, notices and test messages get an HTML part too.
**Why.** People got mail from "Orbyn Forge" for a console with another name, which looks like phishing.
**Notes.** The PNG is made in the browser, so the server needs no SVG renderer. Webhook and Slack messages and the CLI keep the Forge name.

## D-306 Security settings show what they rest on, and some can be tightened

**Status.** In force. Amends D-301; extends D-097, D-302 and D-303.
**Decision.** An approval records its proof: a person's factor or an elevated key. `[security] privileged_approval_days` can make approvals expire for webhooks and tag watches (off by default). A platform administrator chooses which second factors people may set up; existing ones keep working, but where codes are off, an account with a passkey cannot step up with a code. The CLI steps up through the browser. Raw port tunnels need a reason. Nodes report their own allowlist.
**Why.** Operators could not see these facts, or could not demand more.
**Notes.** Repair ignores the expiry: an old approval must not keep a service down. The main checkpoint file failing is now told like the copy.

## D-307 The server state is a trait object, and tests run with an optimised Cedar and SQLite

**Status.** In force.
**Decision.** `AppState` wraps `Arc<dyn AsRef<Services> + Send + Sync>` instead of being `Arc<Services>`, and is used the same way through `Deref`. Development builds optimise `cedar-policy`, `cedar-policy-core`, `libsqlite3-sys`, `ring` and `forge-secrets`, as they already did for password hashing.
**Why.** To prove that a handler is `Send`, the compiler walked every type in the server, about 12 ms for each of 20,000 checks: more than half the build time of `forge-server`. Each test server spent 4 of its 6 seconds validating access policies with unoptimised code.
**Notes.** No validation was removed. `cargo nextest run` is faster than `cargo test` here, because tests in one process share limits such as password hashing.

## D-308 A rollout records the copy that serves, and the console shows every pod

**Status.** In force. Extends D-177.
**Decision.** Before a side-by-side rollout starts a new copy, the unslotted instance it replaces gets its own slot row with all the traffic. When traffic moves, the instance's `deployed_release` follows. A new copy that cannot start leaves the instance `deployed` while another copy serves. `GET /services` returns the `slots`, and the console shows one circle per copy instead of separate status and replica columns.
**Why.** An endpoint applied during a service's first rollout lost its working upstream. A failed new copy marked a healthy service as failed, and the reconciler stopped looking after it.
**Notes.** The deployment still carries the error of a failed rollout.

## D-309 A rollout has its service to itself, and Forge looks after what it leaves

**Status.** In force. Extends D-177 and D-308.
**Decision.** While a rollout runs, an in-place deploy or a removal of the same service answers `409`; a watched tag waits. When a copy takes the traffic, the instance records the rollout's job and is meant to run, as after an in-place deploy. A node that a release leaves out drops to 0% and out of the endpoints, and is drained, before the service is removed there.
**Why.** On a lab, a deploy during a rollout replaced the serving copy. A service released only by rollouts was not restarted after a crash, because no job said as whom. Edges kept removed nodes as upstreams.

## D-310 Container reads are answered without a job

**Status.** In force. Amends D-019 and D-206.
**Decision.** Read-only container operations (`info`, `list`, `images`, `inspect`, `logs`, `stats`, `runtime`) are answered in the API call with one signed command to the node, without a job. The handler authorizes first and denials are audited; successful reads are not. The output is only in the answer of that call. Changes, and `inspect` with `reveal_env` (D-101), stay `agent.command` jobs.
**Why.** Open pages created several jobs a minute, and a live log one every two seconds, in a table that is never pruned. A read that is answered in the same request needs no retry or resume.
**Notes.** `GET /jobs` resolves a page of jobs together: 85 queries instead of 2,095 for 500 rows.

## D-311 Path rules carry the weights of a canary

**Status.** In force. Extends D-177.
**Decision.** A path rule has the same upstream weights as the default rule; the field is left out when empty. When one weight is not 100, every active server gets an explicit weight. Agents report the `rule_weights` fact, and a canary behind a path rule on an edge without it is refused before any copy starts. IP hash with standby targets is refused on save.
**Why.** Canaries behind a path rule split traffic equally, and Nginx counts a missing weight as 1, not 100. Older agents refuse unknown fields, so the rollout would have stopped halfway.
**Notes.** Strategies that move all traffic at once need no weights and work with every agent. Docker Swarm rollouts are not checked beforehand.

## D-312 Edges prove that they reach a new copy before it gets traffic

**Status.** In force. Extends D-177.
**Decision.** Before a slot copy takes its first traffic, every edge of every applied endpoint opens a TCP connection to it, at the address and port the endpoint will use, up to three times. A failed connection stops the rollout and the old copy keeps serving. An older agent, an edge that does not answer, or an edge that is the node itself only gives a warning. The probe command has a TCP-only mode, announced by the `tcp_probe` fact.
**Why.** The readiness gate runs on the service's own node, so a firewall that closes 20000-29999 showed only as failed requests after the switch. A ping does not prove that a port is open.

## D-313 A switch per service makes ordinary deploys follow the release strategy

**Status.** In force. Amends D-177.
**Decision.** `service.deploy_strategy.<id>` is `off`, `on` or `auto`. With it, **Deploy**, webhooks and watched tags change only the image, create a release and roll it out. Existing services are off; new ones are `auto`: on once an endpoint routes to them and they mount no writable volume. A strategy that cannot run is refused, never replaced by an in-place deploy. A webhook's `status_url` follows the rollout job to its end. An in-place deploy corrects the serving copy's ports and release (`0`: no release describes it).
**Why.** Webhooks replaced the running copy, about a second of failed requests, although the service had a strategy.
**Notes.** Privileged approvals carry over between both ways, tag aside.

## D-314 The first side-by-side release is refused while others use the container name

**Status.** In force. Extends D-177.
**Decision.** Slots rename the container once. Before a service's first slotted release, Forge searches the plain variables, commands and entrypoints of the workspace's other services for the old name. A match answers `409` `container_name_in_use` until `allow_name_change` is sent. The caller sees only the names of services they may view. An endpoint is the stable name.
**Why.** Pipelines never read the notes of a plan, and the services that used the name broke only after the old copy had gone.
**Notes.** Sealed values, mounted files and stacks are not searched. A stable name on the node can come later.

## D-315 `private` in an endpoint's allow list keeps it inside the network

**Status.** In force.
**Decision.** `private` in `access.allow` is replaced on save by loopback, the private IPv4 ranges, 100.64.0.0/10 and the IPv6 unique local addresses. There is no separate kind of internal endpoint and no listen address.
**Why.** Nginx listens on every address, so a private name or node does not keep others out. The allow list does, on agents of every version, and the stored addresses show exactly who is admitted.
**Notes.** It does not close the service's own ports or identify callers; the ingress guide says so.

## D-316 Rollouts wait less, and an update keeps what it does not name

**Status.** In force.
**Decision.** Health gates ask every second, a copy must stay ready for 5 s and drains for 10 s unless a document says otherwise. The agent sets Docker's start period (at least 60 s) and start interval (2 s) on containers with a health check; requests that carry one use Engine API 1.44 where the engine has it, because older versions drop it. An image named by digest that the node has is not pulled. An update or document without `on_node_failure` keeps the stored one; a services file still resets it.
**Why.** Most of a rollout was waiting: Docker runs the first check after a whole interval. A lost policy changed behaviour silently.
**Notes.** Releases keep the timings stored with them.

## D-317 The release strategy can be picked for a service

**Status.** In force. Adds to D-313.
**Decision.** The deploy setting holds an optional strategy, startup timeout, stabilization period and drain timeout. **Deploy**, webhooks and watched tags use what is set, and the last release's for the rest. A deployment document uses the one it names and does not change the setting. Another strategy keeps the last release's timings and approvals; a canary gets the steps 10, 50 and 100.
**Why.** Choosing blue-green took a YAML document, and turning the switch on silently meant rolling.
**Notes.** Forge does not go back to the last release's strategy by itself once one is picked.

## D-318 Prebuilt release dependencies are named by their content

**Status.** In force. Amends D-166 and D-210. Amended by D-319.
**Decision.** The prebuilt artifact's name ends in a hash of the external packages, manifests, Cargo configuration and image. `duckdb-prebuilt.yml` also runs on `develop`, does nothing when the hash is published, and otherwise adds to the newest artifact; it does not compile the `forge-*` crates. Releases link `forge-server` apart from the other binaries, with the same package selection. CI runs lint and tests in parallel, and only pushes save caches.
**Why.** Every version bump rebuilt DuckDB for up to an hour. The old name ignored features, so v0.0.9, which added `parquet`, compiled DuckDB during the release and took 44 minutes.
**Notes.** Seven releases, v0.0.6 to v0.1.1, had three different hashes. Fat LTO and one codegen unit stay (D-212): 16 units for the server and agent cut the x86_64 server build from 17 to 11 minutes but made binaries 20 to 40 % larger.

## D-319 Releases are built on the release branch, before the tag

**Status.** In force. Amends D-166 and D-318.
**Decision.** A push to `chore/release-<version>` runs `release.yml` without signing or publishing. A tag or dry run takes those binaries when the run was a push to that branch in this repository, succeeded, and its commit has the same Git tree; it waits for a matching run that is still going, and builds in every other case. Release builds no longer use a Rust cache on Windows.
**Why.** After tagging, a release took about 20 minutes to build what its pull request had already fixed.
**Notes.** The trigger is `push`, not `pull_request`: a push run uses the workflow file of its own commit, so an equal tree also proves how the binaries were built. Nothing is signed on the release branch. The server's build id is the release branch's commit.

## D-320 A container is stopped before it is removed

**Status.** In force.
**Decision.** Before the agent replaces, retires or removes a service's container, it calls Docker's `stop`, which honours the container's own `StopTimeout`; the removal stays forced, so a failed stop never blocks a deploy. The agent's and the server's waits grow by the stop timeout. The server takes the longest of the settings and the releases on that node, because a running copy keeps the timeout it was created with.
**Why.** The forced removal sent `SIGKILL` at once: apps lost work in progress and `stop_timeout_secs` had no effect on deploys. **Stop** and **Restart** gave up after 90 seconds, whatever the timeout.
**Notes.** An app that ignores the signal adds its stop timeout to an in-place deploy. **Remove** on a node's Docker page still removes at once.

## D-321 The agent's helper keeps the node's Docker events

**Status.** In force.
**Decision.** The root helper follows Docker's `/events` and keeps the last 1000 in memory, without `exec_*`; reading a node's events answers from that list, or asks Docker directly while it is not followed. The server narrows the answer by action and container, so nodes with older agents filter too.
**Why.** Docker remembers only 256 events and each command health check makes three, so starts and stops were gone within minutes. A filter alone cannot bring them back.
**Notes.** The list is lost when the helper restarts, except what Docker still has. Rollout step times are stored on the deployment (`step_times`, migration 0024).

## D-322 Secret fields are masked text fields

**Status.** In force.
**Decision.** In the console, a secret that is not the password of a Forge account (a variable, a registry token, a node's SSH password) uses `SecretInput`: a text field masked with `-webkit-text-security`. `type="password"` is only for account passwords; a test checks it.
**Why.** Browsers put the saved Forge login into any password field and ignore `autocomplete="off"`, so opening a service's settings replaced a stored secret in the form, and saving would have kept it.
**Notes.** A browser that cannot mask text gets a password field with `autocomplete="new-password"`.

## D-323 Exact versions come from the nodes and registries, and stay where they are

**Status.** In force. Extends D-035 and D-195.
**Decision.** A package's versions are what each node's repositories offer, including the vendor's repository the recipe would add (read from a scratch folder; the node is not changed), or the tags of its image. Lists are stored, read again daily and on demand, and kept when a read fails. An install names a listed version; each node gets its own build of it. The catalog channel (`17`, `stable`) stays the installation's key. An exactly installed OS package is held (`apt-mark hold`, `dnf versionlock`); Forge's own update moves it. Only packages without data go back a version.
**Why.** The release feed knows only each line's newest version, not what a node can install. Holding was chosen over reporting because an unrelated upgrade would otherwise move a database.
**Notes.** Packages installed from a channel, and every earlier installation, are not held. Agents say they can do this with the `package_versions` fact.

## D-324 The server puts events in words, once, and stores them

**Status.** In force.
**Decision.** The new crate `forge-activity` turns jobs, health changes, alarms, container exits, node changes and a list of audit actions into events with a title, target, environment, actor and short error. Events are stored for 14 days (routine checks one day) in `activity`, and one job stays one event. An event names the resources a reader must be able to view; the socket and the history check each of them. Payloads and output are never copied. Failed checks are shown like any other failure.
**Why.** The console got job kinds, ids and steps, so it could not say what happened, and a refresh lost everything.
**Notes.** Audit actions appear only when they are on the list. Agents report container exits, so nodes with older agents send none.

## D-325 Terminal commands are read from the kernel's process events

**Status.** In force.
**Decision.** The root helper follows the processes of terminals opened through Forge with the kernel's process events, masks secrets and sends the command lines. They are stored apart from the audit log for `[audit] command_days` (90) and read with `audit.read`. Alert rules on terminals and commands hold regular expressions and are compared when the event happens; messages leave out the command unless the rule includes it.
**Why.** Audit rules would clash with a node's own `auditd` and fill its system log; shell history is easy to turn off; eBPF needs a new toolchain.
**Notes.** Built-ins, input to programs and Windows are not seen. Root can get around it: this is a record, not a barrier.

## D-326 The agent uses zbus 6.9; the CLI's keyring stays on zbus 5

**Status.** In force.
**Decision.** The agent moves to `zbus` 6.9, which fixes RUSTSEC-2026-0724: one message with an unknown header field stops a program from reading its bus connection. The CLI's credential store (`keyring`, through `secret-service` 5) still needs `zbus` 5, so the advisory is ignored with a reason, and a ban in `deny.toml` allows the old version there only.
**Why.** The agent talks to systemd over the system bus, which every local user can reach. The CLI uses the user's own session bus for one lookup. A second major version in the tree was accepted for this.
**Notes.** Drop the exception when `keyring` ships a store on `secret-service` 6.

## D-327 Console addresses use names; ids keep working

**Status.** In force.
**Decision.** The console's router shows `/nodes/lab-a` and `/services/shop/production/api` instead of ids, in the address bar, links and filters. It translates in one place (`src/console/src/lib/entityUrls.ts`), from lists the console already reads; pages and the API still use ids. Services and stacks carry their project and environment, because names repeat between environments. Of two equal names the oldest keeps the plain one. An address with an id always works.
**Why.** Ids cannot be read, typed or recognised in a chat. A slug column would need rules for renames and clashes in every table.
**Notes.** A rename breaks saved links that use the former name.

## D-328 A removed copy leaves the endpoints, and site logs are rotated

**Status.** In force.
**Decision.** Removing a service from a node re-applies its endpoints, unless a release drained the node first (D-309). The removal succeeds even when an edge cannot be reached. A copy that was placed but never deployed gets no local name. The helper writes a logrotate rule for `/var/log/nginx/forge` once, when it applies a site, and never changes an existing one.
**Why.** Edges kept a removed copy until the next deploy and hid it by retrying. The nginx package rotates the files in `/var/log/nginx`, not in its folders, so site logs grew without limit.
**Notes.** The endpoint keeps its last configuration when the only copy is removed. Rotation reaches a node when a site is next applied there with a current agent.

## D-329 The reconciler follows the restart policy

**Status.** In force. Amends D-177.
**Decision.** The service reconciler reads the service's restart policy. `no` leaves a stopped or missing copy alone, `on-failure` starts one that ended with an error, and `always`, `unless-stopped` or no policy start it again as before. Containers and systemd services are treated alike.
**Why.** Docker obeyed the policy and Forge undid it 15 seconds later, so a job that should run once ran again and again.
**Notes.** Moving copies off a lost or drained node does not depend on the policy.

## D-330 Unhealthy copies leave the endpoints, per service

**Status.** In force. Extends D-309 and D-328.
**Decision.** A switch per service, off by default, takes a copy whose health checks fail out of the service's endpoints and puts it back when they pass. A loop in `forge-ingress` compares the reports every 10 seconds, changes a service at most once in 30 seconds and applies the sites again. It never takes out the last healthy copy, and a copy without a fresh report stays as it is.
**Why.** nginx only notices refused connections. Off by default, because a wrong check would otherwise remove working copies after an update.
**Notes.** The held copies are stored (`service_traffic_holds`), so every later apply leaves them out too.

## D-331 A deploy checks the node's networks and addresses; `mesh:` ports

**Status.** In force.
**Decision.** Before anything changes, a deploy asks each node for its Docker networks and addresses and is refused when the service names one the node lacks; placing a service only warns. `mesh:8080:80` publishes on the node's own cluster network address and on `127.0.0.1`. The server fills the address in per node, so agents need no change for it.
**Why.** A service with one node's address in its ports, or a network made by hand, failed on the second node halfway through a release. Creating networks stays manual, because Forge cannot know their driver or subnet.
**Notes.** A node that does not answer is not refused. The agent reports every address in the fact `addresses`; the older `interfaces` fact leaves out bridges and IPv6.

## D-332 Container shells need MFA, system folders are read-only, and nothing runs unaudited

**Status.** In force. Amends D-100 and D-114.
**Decision.** `container.exec` joins the MFA guardrail. File operations read `sudo`, cron, systemd, sign-in and library-loading files on Linux nodes but never change them, whatever the role; `.ssh` is protected in every folder. A terminal, a single command and a container shell start only after their audit entry is stored.
**Why.** A shell in many containers is root on the node, so it deserves the same check as a terminal. What is written to the system folders runs as root later, without a trace; a terminal records it as a command.
**Notes.** The list is in `forge-core/src/files/system_paths.rs`; the server and the agent both check it. It does not apply inside containers.

## D-333 Login grants say who may use which account on a node

**Status.** In force. Extends D-078 and D-100.
**Decision.** `terminal.open` says who may connect to a node; a login grant narrows it to accounts on a scope, for a person or group, with an optional command list and expiry. The server checks it when a terminal opens, per command, on every recheck and for tunnels to the SSH port. A wildcard never covers accounts the agent reports as privileged. Updated installations start in a mode that only reports; new ones enforce.
**Why.** Every operator could be `root` everywhere. Grants are data in `forge-remote-policy`, not Cedar, because accounts are strings a node reports, not entities.
**Notes.** Reports come from `sudo -l` and the groups; a node that says nothing counts as fully privileged.

## D-334 The history keeps the command as it was sent and how it ended

**Status.** In force. Extends D-325; reading it needs `remote.history` instead of `audit.read`.
**Decision.** A session's record also holds the source address, the login grant, the command sent (masked, cut at 4,000 characters, with length and SHA-256), and its outcome: exit status, bytes, reason. An exec or attach through the Docker API is recorded too. Kept 180 days.
**Why.** Nodes report what ran, not what somebody asked for or whether it worked. An unknown result stays unknown: no exit status, never "failed".
**Notes.** The hash is of the masked command, and an input under 1 KiB is not hashed at all, because a hash lets somebody test guesses of a password. The masking code moved to `forge-secrets`, shared by agent and server.

## D-335 An access window belongs to an assignment and is decided in the engine

**Status.** In force. Extends D-086.
**Decision.** An assignment can carry a window: days, start, end, IANA zone, first and last day. The authorization engine links the assignment only while the window is open, so every enforcement point follows it. A shell is warned 10 and 1 minutes before and then closed; a single command may finish within the window's minutes (15 by default). Only a closed window gives those minutes, never access that was taken away.
**Why.** A check in the terminal alone would leave deploys and the API open. The engine already unlinks expired assignments the same way.
**Notes.** Other access is not limited; the effective view and `--at` show both. Changing a window means a new assignment, so the audit log shows both.

## D-336 Rules look at the text of a command and never replace access control

**Status.** In force. Extends D-333.
**Decision.** Before a command or shell starts, the strictest matching rule decides: allow, reason, approve or block. What the parser cannot be sure of is unknown and only an exact rule allows it. An approval covers one person, node, account, command and input, is used once in one SQL statement, and access and rules are checked again. Requester, their service accounts, API keys and connectors cannot approve. Break-glass goes past approvals, not blocks, and stays open until somebody else reviews it. Clients opt in with `ask=true`; others are refused.
**Why.** Text matching stops mistakes, not attackers, so grants and accounts stay the boundary.
**Notes.** No rules by default.

## D-337 Recordings hold what a shell showed, never what was typed

**Status.** In force. Extends D-325.
**Decision.** The server records the output and size changes of shells, and of single commands with a terminal, as asciicast v2: on nodes with a protected environment by default, 30 days, at most 20 MB. A rule can keep the output of a command, at most 256 KB. Files are written in pieces, each sealed with the master key and bound to its session and place. Watching needs `remote.replay` with MFA and is audited before anything is sent. A failed recording raises an alarm, or refuses the shell when the policy requires recording.
**Why.** Recorded keystrokes would hold passwords typed at hidden prompts. The relay sees every shell, so agents need no change.
**Notes.** Whether recording is required is one setting, not one per rule. A full recording counts as failed: otherwise a flood of output would switch it off.

## D-338 Nodes report the accounts that can log in without Forge

**Status.** In force. Extends D-333.
**Decision.** The helper counts the keys in each login account's `authorized_keys` files and says whether its password works with the node's `sshd` settings. The agent sends this with the node's facts. `GET /remote-access/direct-logins` shows it to those with `user.manage` on the node, and the node facts in the API leave it out. Forge changes nothing.
**Why.** Grants, rules and recordings cover what goes through Forge. A key placed by hand goes past all of them, so it must at least be visible.
**Notes.** No key, comment or hash leaves the node. `Match` blocks, `AllowUsers` and `AuthorizedKeysCommand` are not looked at. A node that does not say is shown as not known, never as safe.

## D-339 Recordings are packed and share a limited space

**Status.** In force. Extends D-337.
**Decision.** Each piece of a recording is packed with zstd before it is sealed; pieces written by 0.1.6 are read as they are. All recordings together take at most 10 GB (1 to 10,000). Every five minutes Forge measures the files and deletes the recordings that ended first until the rest fits, never one of an open shell. The audit log gets one entry with the number, the size and up to which end they are gone.
**Why.** Without a limit a few busy shells could fill the server's data disk, which stops everything else.
**Notes.** The other choice was to stop recording when the space is used up. Then a flood of output would switch recording off, or lock everybody out when recording is required. The size is measured, not stored, so it also counts recordings a crash cut.

## D-340 A node's environments are its own and those of what runs on it

**Status.** In force. Extends D-336 and D-337.
**Decision.** Rules, recordings, approvals and the command log ask one port, `NodeEnvironments`: the node's own environment, those of its services and stacks, and in a Swarm cluster those of everything in the cluster. A rule that asks or blocks holds when any of them is in its scope. A rule that allows vouches for a command only when its scope covers all of them.
**Why.** Nodes of a cluster usually have no environment of their own, while a shell on a node reaches everything that runs there.
**Notes.** Roles and login grants still follow the node's own place. Giving access to a node because one service of an environment runs there would also open the other environments on it.

## D-341 The Windows CLI passes on what the console sends, and recordings play at one pace

**Status.** In force. Extends D-337.
**Decision.** In a terminal, `forge` on Windows turns on virtual terminal input and passes the characters of the console's key records on, as `ssh` does. It keeps no key table of its own. Recordings play at an even pace in the console and the CLI: about three lines a second, pauses of one second at most, 20 seconds at most for one long output. The original timing is a choice, and so is plain text.
**Why.** The console answers questions of a remote program with characters that have no key code. A reader that goes by keys loses the Escape, and `vi` writes the rest into the file. With the original timing, a short session is over before anybody can read it.
**Notes.** Tried in a ConPTY console on Windows Server 2022 and 2025. The rules for the pace exist twice, `pace.ts` and `pace.rs`, with the same test cases.

## D-342 The task manager shows apps, and watching a node costs it little

**Status.** In force. Extends D-080.
**Decision.** The console groups processes by app: Forge service, container, systemd unit or Orbyn Forge. The agent reads container and unit from `/proc/<pid>/cgroup`. CPU is shown as part of the machine; the API keeps percent of one core. The live list and the minute history keep their own last reading. Heartbeats measure CPU and network over a second at least, count hardware interfaces only, and look at the containers' states every 10 seconds at most, or right after a command that may change them.
**Why.** Sharing one reading gave 8% for a busy core. Every heartbeat listed all containers, which costs Docker a fifth of a core at one a second: watching a node loaded it, and the list showed that.
**Notes.** A process of a container shows the uid, since the node's names do not apply there.

## D-343 A failed release without a document rolls back too

**Status.** In force. Extends D-313.
**Decision.** Deploys that follow the release strategy without a document have automatic rollback on, as a document does by default. A document's `rollback.automatic: false` is kept by the deploys after it. Nothing is rolled back when the node refused the new container before it stopped the old one: the running copy goes back on record instead. A copy counts as stable only while its program does not restart.
**Why.** With `recreate` the old copy stops first, so a failure left the service down until a person acted. A container that ended at once passed the readiness gate, because Docker calls one that waits for its next restart running.
**Notes.** Releases from before 0.1.9 do not say whether someone chose the setting. Without a document, they count as not chosen.

## D-344 An in-place deploy fails when the new copy keeps ending

**Status.** In force. Extends D-313 and D-343.
**Decision.** Agents say what the program of a copy does: it runs, restarts or has ended. After an in-place deploy the server asks once a second. The deploy succeeds when the same start was seen for five seconds, or when the program ended with exit code 0 for good. It fails when the program ended with an error, or still restarts after 30 looks. The failed copy stays on record as deployed. Nothing is rolled back.
**Why.** The node only reported that the container started, so a crashing service counted as deployed.
**Notes.** Marking the copy `failed` would stop the reconciler from looking after a service that only waited for its database. Health checks are not asked: an in-place deploy never waited for them.

## D-345 Log searches are words and SQL-like conditions

**Status.** In force. Extends D-128.
**Decision.** The search of `GET /logs` is parsed once, in `forge_core::log_filter`, into an expression that every analytics engine compiles or evaluates. `LogExpr::matches` defines what an expression means; the engines are tested against it. Plain words must all occur, in any order. `=` is exact, `NOT (…)` also finds events without the property, and dates without an offset are the reader's. The names of services, environments and projects resolve only among services the caller may read.
**Why.** The old filter knew eight exact property matches and one phrase, so a second word often found nothing and there was no way to say or, not or greater than.
**Notes.** It is not SQL: nothing of the text reaches an engine except as a bound value. The language needs no new dependency.

## D-346 A service names its environment and project

**Status.** In force.
**Decision.** `GET /services` and `GET /services/{id}` carry `environment_name` and `project_name`, also for a caller who may view neither. Nothing else about them opens.
**Why.** With grants on single services, two services of the same name could not be told apart. Granting `view` on the environment to get a label would open much more than the label.
**Notes.** Where names are missing, the console shows enough of the id to be unique.

## D-347 An application's own level name is kept beside the six levels

**Status.** In force. Extends D-128. Amended by D-349.
**Decision.** Events keep one of six levels. A name Forge does not know (`Audit`, `SEVERE`, pino's `35`) is stored as the property `@l`, returned as `level_name`, and counts as the nearest level. `@Level = 'Audit'` finds the name; order comparisons use the six.
**Why.** Unknown names became Information and the name was lost. A free-form level column would break colours, counts, alerts and ordering in every engine.
**Notes.** The property needs no migration: services cannot send a name that starts with `@` by accident. Names such as `audit` stay out of the plain-text reader, where a sentence may start with them.

## D-348 Counting and exporting logs needs no more rights than reading them

**Status.** In force. Extends D-345.
**Decision.** `GET /logs/values` counts the values of one name inside the engine, over every event the search selects. `GET /logs/export` reads the search page by page and streams at most 100,000 events as CSV or JSON lines. Both take the filters of `GET /logs` and `log.read`, without a second factor, and an export is audited with its search. `now()` in a search is the server's time when it is read.
**Why.** Counting what the page has loaded would mislead. The same events can be read page by page, so a step-up would only be in the way. The export of the whole store (D-297) passes by the rights on services and keeps its MFA.
**Notes.** Long exports give their search slot back between pages. The panel with the events around one uses the existing cursors.

## D-349 Notice, Alert and Emergency keep their names

**Status.** In force. Amends D-347.
**Decision.** `notice`, `alert`, `emergency` and `emerg` still count as Information and Fatal, and are now kept as the event's own level name, also when a plain line has them in its prefix. `@Level = 'Notice'` finds the name; `>=` and the like use the level it counts as. `trace`, `critical` and `crit` stay spellings of Verbose and Fatal.
**Why.** Syslog-style loggers use these beside `info` and `critical`, so searching for Notice returned every Information event. `Critical` is what .NET and Python call their highest level: a name of its own would split Fatal in two.
**Notes.** Stored events do not change. The syslog receiver still stores one of the six.

## D-350 Log ingest keys go with their service

**Status.** In force. Extends D-128.
**Decision.** Deleting a service deletes its log ingest keys, first of all its rows, and tells the nodes and the analytics worker at once. A key is accepted only while its service exists. Migration 0034 removes the keys of services deleted earlier.
**Why.** A key names a service, and the right to revoke it is checked on that service. Without the service nobody could list or revoke the key.
**Notes.** Stored log events stay until their retention ends or somebody purges them.

## D-351 The analytics worker reports which ingest keys nodes used

**Status.** In force. Extends D-128 and D-142.
**Decision.** The worker remembers when each valid ingest key was last used in the files that nodes upload. `forge-server` asks for these times every 15 seconds (`TakeKeyUses`, control protocol 4) and writes them in one transaction. The time is the node's, never later than the server's, and never moves a key's last use back.
**Why.** Nodes upload to the worker directly, so `forge-server` never saw these uses. A key in use looked unused, and somebody could have revoked it.
**Notes.** A reply lost between the two is not repeated; the key's next use reports it.

## D-352 A state counts while its node repeats it

**Status.** In force. Extends D-172, D-177, D-180 and D-298.
**Decision.** Agents repeat their lists of containers, systemd units and package services every minute. `app.instance.state` and `package.state` count for 5 minutes after a report, then they are unknown. Compose services follow the same lists, and the default health check of adopted containers and compose services is derived from them on the server. A rule shows how many of its resources have current data; saving one with gaps warns and does not refuse.
**Why.** Rules read the state of the last deploy as if it were current, so they stayed silent about services that were down. Deriving the check needs no redeploy and no new right for the helper.
**Notes.** A finished one-off compose task is `completed`, not `exited`. Swarm services are not covered. Forge cannot report the failure of its own host.

## D-353 Only a node's report makes a state fresh

**Status.** In force. Extends D-177 and D-352, amends the move rule of D-177.
**Decision.** The time a node last reported a state is stored apart from the time the record changed. What a failed stack deploy left running is registered. Adopted containers turn `stranded` with their node, but Forge never starts or moves them. A service leaves a lost node only for an empty node or one of the same kind, protected or not. `forge system apply` names the nodes of protected environments, and a script must choose with `--agents`.
**Why.** Marking a service stranded made its old state look new, so alarms ended by themselves. A staging service could move to production, and one command changed production agents unasked.
**Notes.** A silence on a node does not cover the services there: they can belong to an environment its author has no role on.

## D-354 An alert email tells one story in plain words

**Status.** In force. Extends D-113, amends the content of D-119.
**Decision.** The subject, the plain-text part and the HTML part are written from one story per kind of alarm: what happened, what it means, pictures, facts and at most three steps. Facts around the alarm (copies, last contact, earlier alarms, the rule's limit) are read when the mail is sent, are optional, and stay out of the webhook payload. **I'm on it** and **Silence** open the alarm in the console, which asks first.
**Why.** Readers did not understand mails made of rule names, subjects and ids. Mail scanners open links, so a link must not change anything.
**Notes.** Other services are named only from the alarm's own environment, because `alert.view` covers one resource. The severity left the subject.

## D-355 The ingress changes only what belongs to Forge

**Status.** In force. Extends D-169.
**Decision.** A cluster profile's Nginx settings go into the `server` blocks of Forge's endpoints, not to `http {}` level; only the custom block and `worker_connections` stay global. Names no endpoint serves get no answer, unless the node has its own `default_server` or an endpoint has `default_site`. New endpoints mask secrets in their access log; existing ones keep their setting. A certificate that misses a name or could not be renewed is shown and can raise an alarm, under the id `<site>@<edge>`.
**Why.** Nodes also serve sites Forge does not manage, and applying a profile changed them. Nginx answers unknown names with whichever site comes first.
**Notes.** Agents tell with the fact `site_options` that they read the new fields; an endpoint without them still applies on older agents.

## D-356 A check asks about something the access rules know

**Status.** Amended by D-357. Extends D-117, D-118, D-353 and D-355.
**Decision.** Access to an alarm, its deliveries, its emails and its live event is checked on `seen_through`: the node of an installation, the workspace of a certificate, otherwise the resource itself. The helper answers one more unsigned request, `edge_traffic`: sums of the last minute from the fixed traffic log. A stack deploy waits for its one-off tasks to end, for a limited time when only the restart policy says that they are tasks.
**Why.** Installations and certificates are no Cedar entities, so every such check refused everybody and policies emailed nobody. The agent may not read Nginx's logs and reported no traffic instead of an error, which also left the gates of canary releases without data. A failed migration looked like a good release.
**Notes.** A cluster's HSTS setting still applies to all of its endpoints; the editor says so.

## D-357 The endpoint decides about HSTS, and an alarm says that it recovers

**Status.** In force. Amends D-355 and D-356.
**Decision.** `hsts` of an endpoint always decides. The cluster's setting is the default for new endpoints, settled by the server when a request leaves it out. `GET /alarms` adds `recovering` (`since`, `until`) to a firing alarm whose problem is over while the recovery hold runs; its state stays `firing`. An email delivery shows its `Message-ID`.
**Why.** A switch in the endpoint that did nothing misled people. A node that was back for minutes still looked offline. A mail server that accepts a message says nothing about the mailbox, so people need something to search for.
**Notes.** `recovering` is read from the evaluator's stored state, not kept with the alarm.

## D-358 Administrators see the main data store and clear finished history

**Status.** In force.
**Decision.** **Settings → Data store** shows the engine, its size and the tables by area. Clearing takes a kind of history and an age, never a table or SQL. It keeps what is still referred to: last jobs, the job behind a privileged approval, the current release's deployment, alarms with unsent messages. The audit log, the terminal command log and configuration have no clear action in any API. All of it, reading included, takes the platform administrator role itself; an access profile cannot grant it. A running Forge compacts at most 200 MiB; `forge-server db compact` does the rest offline.
**Why.** Jobs, deployments and alarms were kept for ever. Reconciling runs as the principal of a resource's last job, so deleting by age alone would stop it.
**Notes.** `VACUUM` took 1.7 s for 100 MB and 12 s for 500 MB; writers give up after 5 s.

## D-359 Expensive analytics work is logged, and the server has a soft memory limit

**Status.** In force. Extends D-140 and D-141.
**Decision.** The worker logs a request or export that takes 1 s or during which its memory grows by 64 MiB, a DuckDB job that takes 1 s, and a jump of 64 MiB between two usage samples. The lines name the kind of work and figures, never search text, SQL or an engine's message. The installer's unit has `MemoryHigh=75%`, which slows and never kills.
**Why.** A memory burst on a server could not be explained afterwards. The unit had no limit at all.
**Notes.** The limit is a share because the embedded engine runs in the same unit with a budget of its own. `rows` are those found; DuckDB does not tell how many it read. Existing units change only when the installer runs again.

## D-360 A failed release is the service's failure, once

**Status.** In force. Extends D-118.
**Decision.** `app.deploy.status` has a series for each service that is deployed as releases: how its newest rollout ended, leaving out rollbacks Forge started itself. Failed and rolled back both read `failed`; a deploy in place that came later ends it. An instance that failed in that rollout is left out, so one failed release is one alarm. It names the service and no node.
**Why.** A new copy that fails next to one that serves leaves the instance `deployed`, which the reconciler needs, so "Deployment failed" stayed silent.
**Notes.** A subject of its own would have left every existing rule silent.

## D-361 The registry check tries to pull

**Status.** In force. Extends D-158.
**Decision.** After signing in, the check asks for the manifests of up to three images in use from that registry, each from another repository. A refusal is `unauthorized` and names the image. "Not found", or no image to ask for, keeps `ok` and says that pulling was not tested. It uses the pinned connections of the sign-in.
**Why.** A token without the right to read packages signs in like a good one, and the next deploy failed.

## D-362 One MCP endpoint speaks the legacy and 2026-07-28 protocol eras

**Status.** In force.
**Decision.** `/mcp` serves the 2026-07-28 revision (no handshake; version and capabilities in `params._meta`, mirrored in `MCP-Protocol-Version`, `Mcp-Method` and `Mcp-Name` headers that must match the body) next to the `initialize` era, which now prefers 2025-11-25. The era is chosen per request; Forge keeps no session. Every message is parsed strictly (one object, `jsonrpc: "2.0"`, string or integer id, object params, no repeated keys or trailing data) before any method runs. Tools, modes and approvals are the same in both eras. The parser lives in `api/mcp/protocol.rs`: it is wire handling with no business rules, so it stays in the HTTP layer (D-208).
**Why.** Clients move to 2026-07-28 at different times, and a stateless server can serve both without negotiation state. Headers are checked but never decide access, so a proxy that rewrites them cannot widen what a call may do.
**Notes.** The 2024-11-05 HTTP+SSE transport is not served. Resources, prompts, streaming, tasks and input requests are not offered in either era. Plan: `design/plans/mcp-plan.md`, step 1.

## D-363 Connectors may name themselves by a metadata document; refresh tokens are taken atomically

**Status.** In force.
**Decision.** `/oauth/authorize` accepts an `https` URL as a connector's `client_id` (OAuth Client ID Metadata Documents, which the 2026-07-28 MCP revision ranks above dynamic registration and ChatGPT prefers). Forge reads the document only after the person has signed in. It fetches through the alert transport's address rules (every resolved address must be public; no redirects, no proxy, TLS verified, 5 s to connect, 10 s in all, at most 64 KiB, JSON only). It checks that the document names its own URL, lists 1–10 valid redirect URIs and allows `none` client authentication. It then stores the client as an ordinary registered client, so codes, tokens, revocation and the console are unchanged. Reads are limited per person, PKCE is checked first, and a new or changed client is audited under the person who signs in. The document is read on every authorization request; a failed read refuses the request with no fallback to a stored copy, and a revoked URL stays revoked. Metadata advertises `client_id_metadata_document_supported`. Dynamic registration stays as it was. A loopback redirect URI matches on any port (RFC 8252 §7.3), now also for `localhost`, with an equal query. Resource indicators compare scheme and host without case. A refresh token is removed and returned in one statement (`DELETE … RETURNING`), so concurrent refreshes cannot both succeed.
**Why.** ChatGPT and newer MCP clients identify themselves this way. Without it they fall back to dynamic registration, or fail where workspaces prefer CIMD. Gemini CLI and other local agents pick a new port at every sign-in. The refresh read-then-delete let two racing requests both rotate one token.
**Trade-offs.** Forge makes an outbound request on a person's behalf. Reading only for signed-in people, and only to public addresses, limits that to what an approved user can trigger. `private_key_jwt`, confidential clients, domain allowlists and caching documents by their HTTP headers are not supported. A refresh that is refused (for example while connectors are turned off) still spends the token, so the agent must sign in again. `[mcp] metadata_allow_local` exists for labs and tests only.

## D-364 Auto mode never changes a protected or unknown environment directly

**Status.** In force.
**Decision.** An MCP change in `auto` mode runs directly only when Forge resolves its target, from its own records, to one environment whose `protected` flag is off. A protected environment, a stack or service Forge has no record of, and tools with no environment (`forge_cancel_job`) queue an approval instead. A malformed id is refused. The approval stores the resolved target; approving resolves it again and refuses with `409` when it changed. The per-connection pending cap (10) is checked and the row written in one transaction that first writes the connection row, so racing calls serialise on SQLite and PostgreSQL. A server-wide bound of 256 tool calls at once joins the per-connection limits. The rules live in the new service crate `forge-agents` (`AgentPolicy`); the MCP handlers call it (D-208).
**Why.** `protected` is the administrator's own production marker. Reading production from the agent's arguments or from names would let an agent decide its own risk. Count-then-insert let racing calls pass the cap.
**Trade-offs.** Some changes that ran in `auto` (cancelling a job, refreshing a stack that does not exist) now wait for a person. Limits are per process.

## D-365 AI connections may be limited to chosen projects and environments

**Status.** In force.
**Decision.** The consent page may limit a connection to a scope: project and environment ids of the workspace, at most 50, never empty. An environment is in scope when it is named or its project is, read from Forge's records at each call. A scoped connection is offered only tools whose target resolves to one environment (the stack tools and `forge_get_service`) and `forge_approval_status`. Every other call, and every target outside the scope or unknown to Forge, is refused before any handler runs and audited. A project list shows a scoped connection only the covered environments. Approving re-checks the scope. The scope is stored as JSON in `agent_connections.scope` (migration 0036); `NULL`, the value of every existing connection, keeps its reach: everything the person can reach. Cedar still applies to every call.
**Why.** Mode alone could not keep an agent away from unrelated projects. Fleet-wide reads (nodes, jobs, files, the audit log) have no project boundary, so refusing them is the only honest way to keep a scope.
**Trade-offs.** Scoped connections are much less capable. Scopes cannot be edited: revoke and reconnect. Rolling back below migration 0036 drops every scope and widens scoped connections: revoke them first.

## D-366 Changes that never finished are unknown; operation keys name one change

**Status.** In force.
**Decision.** A record claimed for running (`approved`) and unfinished 10 minutes after it was claimed becomes `unknown` the next time approvals are read, listed or queued. Forge never runs an `unknown` change again; a run that finishes late still records `executed` or `failed`. Change tools take an optional `operation_key` (1–128 letters, digits, `.`, `_`, `:`, `-`), stored in `approvals.operation_key` (migration 0037) and unique per connection. The lookup, the pending cap and the insert share the connection-row lock. The same key with the same tool and arguments returns the first change in its current state; with anything else it is refused. Keys never reach the REST endpoint.
**Why.** A crash between claiming and recording left a change `approved` forever, and replaying it could repeat a change that happened. Agents retry after timeouts; without a key each retry made another request.
**Trade-offs.** Ten minutes is a guess at the longest synchronous run. Identical arguments without a key are never treated as a duplicate, because restarting a service twice can be intended.

## D-367 What an agent reads is redacted, and its sensitive reads are audited

**Status.** In force.
**Decision.** Every result an agent reads passes one function: decode text, then redact. That covers a direct call's result and an approved request's stored result, which `forge_approval_status` returns. Redaction replaces non-empty values under secret-like names (`password`, `secret`, `token`, `private_key`, `api_key`, `authorization`, `credential`, `cookie`, `dsn`, `sealed`, …) except reference names (`*_id`, `*_at`, `*_count`, `*_keys`, `*_name`), and masks URL passwords in values. Error text, log messages and command output are also searched for `NAME=secret` pairs, authorization headers and known key formats. With `[mcp] audit_reads` (default on), each call that reads files, logs, log counts or the audit log records `mcp.tool.read` with the tool, node, services, HTTP status and size, never the path, query or contents.
**Why.** An approved request stored the approver's whole REST response for the agent to read. Files and the audit log are where an agent can collect data, so a record of what kind of thing it read, and how much, is needed without storing the data again.
**Trade-offs.** Matching misses secrets under ordinary names, in file contents and in unusual free text, and can hide a harmless value. `{"key": "API_TOKEN", "value": "…"}` pairs are not recognised. Paths are not audited.

## D-368 Direct auto-mode changes are recorded before they run

**Status.** In force.
**Decision.** A change an agent runs directly in `auto` mode writes an `approvals` row of kind `mcp.auto`, status `approved`, before the REST request runs, under the same connection lock as queued approvals but with no pending cap. The outcome is stored as `executed` or `failed` with the agent's redacted view of the result. A repeated `operation_key` answers from that row and never runs the change again. The sweep settles a row left `approved` as `unknown` (D-366). Nobody can approve or deny an `mcp.auto` row.
**Why.** Without a record an operation key protected only queued changes, and a stop mid-run left nothing to reconcile. One table gives one history, one sweep and one console page.
**Trade-offs.** Every direct change adds a row, kept 90 days. The console lists the newest 200 rows, so a busy auto connection can push older ones off; the audit log keeps the full record. A failure to write the outcome is logged, not returned, because the change already ran.

## D-369 More MCP read tools are a preview behind a setting

**Status.** In force.
**Decision.** Thirteen read-only MCP tools (projects, alarms, alert rules, logs, deployments, releases, sites) wrap existing `GET` endpoints, so each handler's Cedar check and audit apply unchanged. They are listed and callable only with `[mcp] preview_tools = true` (default off), and a scoped connection (D-365) gets only the project list and the releases of its own services. Each result passes a per-tool field allowlist before redaction (D-367): sites lose `config`, alert rules lose `spec`, deployments lose `plan` and `request`, releases keep only identity and description fields. `forge_search_logs` is a sensitive read (D-367). Approvals never hold preview tools.
**Why.** Agents need more than nodes to diagnose a fleet, but these payloads can carry environment values and credentials. A default-off setting lets labs try them without widening what every connection reads.
**Trade-offs.** Log lines are untrusted data and are redacted by pattern only (D-367). Allowlists must be updated when an endpoint adds a field an agent should see.

## D-370 MCP release and service tools: existing releases only, behind a switch

**Status.** In force.
**Decision.** `[mcp] lifecycle_tools` (default off) offers `forge_service_instance_action` (`start`, `stop`, `restart` only; write), `forge_deploy_release` and `forge_rollback_release` (destructive: a person approves each one in every mode, with MFA when the server requires it). Each names a service, which Forge resolves to its environment for the protected-environment guard (D-364) and scopes (D-365). Rollouts take an explicit release number and nothing else; rollback has no "previous release" default. An approval names the service, environment, node, release and serving release from Forge's records, for the person only. An instance action whose job fails is recorded as `failed`. Results keep only the deployment record. Approving a lifecycle approval while the switch is off returns `409`. Deployment documents (plan, validate, apply) and deployment pause, abort or approve are not offered.
**Why.** Deployment documents can mount host paths, ask for privileged containers or carry secrets, so an agent works only with releases a person created. An explicit number binds what the person approves to what runs. The REST handlers keep their own gates (four-eyes `deploy.approve`, MFA, privileged mounts) and run as the approving person.
**Trade-offs.** An agent cannot propose a new release. Instance `stop` runs directly in auto mode in an unprotected environment, like the stack service action. The tools stay off until the threat model is signed off.

## D-371 The console shows the MCP setup from Forge's own checks only

**Status.** In force.
**Decision.** `GET /api/v1/mcp/status` gives any signed-in person the MCP address, checks made from Forge's own settings (MCP on, a pinned public address, https, not a loopback or private host) and the waiting requests of their own connections. Holders of `user.manage` also get the `[mcp]` switches and totals. The console shows it under **Profile → Tokens & API keys → AI integrations**, with setup steps per app, and never edits `[mcp]`: it stays in `forge.toml`.
**Why.** People need the exact address and a plain reason when an app cannot connect. Forge makes no outbound call to test reachability.
**Trade-offs.** A passing check does not prove a cloud AI provider reaches Forge. Per-app steps can go stale between app versions.

## D-372 Forge is listed as a plugin that asks for the user's own address

**Status.** In force.
**Decision.** Forge is offered free in AI app directories only in forms that take each user's own `/mcp` address. The Claude plugin (`scripts/packaging/claude-plugin`) holds that one setting and two skills: no hooks, scripts or credentials. This repository is its marketplace, and the same folder is what Orbyn submits to Anthropic's directory. Orbyn runs no relay, hosted OAuth broker or tenant registry. The owner submits each listing.
**Why.** Every Forge lives at its owner's address. A central endpoint would route their credentials and data through Orbyn.
**Notes.** Claude on the web ignores a server whose address the user supplies, so people add a custom connector there. ChatGPT allows per-customer addresses only to developers it already works with. Routes and steps: `design/plans/mcp-distribution.md`.

## D-373 Agent calls are limited, checked and placed before Forge does work for them

**Status.** In force.
**Decision.** A `tools/call` takes its rate and concurrency slot before any lookup, record or audit write, and limit refusals are logged rather than audited. Before a change's target is resolved or queued, the target's read route is called with the agent's token, so Cedar decides whether the person can see it. In auto mode the target is re-read after the change is recorded and just before dispatch. Scoped connections get the project, environment, stack and service lists, cut to the scope.
**Why.** This came out of review of the MCP branch: work done before the limits, approvals queued for unseen resources, a protection race, and scoped agents unable to find their resources.
**Trade-offs.** Protection switched on during dispatch itself is still not seen (threat model, section 5).
