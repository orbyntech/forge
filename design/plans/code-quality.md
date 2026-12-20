# Code quality plan: smells, patterns and refactoring work

This file is a work list for whoever picks up code-quality work on Orbyn Forge,
human or agent. It records what a three-part review found (architecture, Rust
code smells, the React UI), with evidence, a fix for each item and a way to
tell when the item is done. You do not need any other context to start, apart
from `CLAUDE.md`, `ARCHITECTURE.md` and `DECISIONS.md`.

The order to work in is set by [`refactor-plan.md`](refactor-plan.md), which
groups these items into steps and adds the crate structure and build-speed
work. Pick items in that order.

The evidence was re-checked against `master` at commit 360609f on 2026-12-03
(refactor step P4). Counts, paths and line numbers match that commit. Object
Storage was removed (D-180), so entries that cited `api/storage.rs`,
`jobs/storage.rs`, `forge-s3` or the storage console pages now say so.

Security issues are not tracked here. Report them privately as `SECURITY.md`
describes, through GitHub Security Advisories. Some entries name an earlier
security finding ID (for example S1) for context only.

## How to use this file

1. Pick one item. Each has an ID: `A` for architecture, `R` for Rust code,
   `U` for the UI. Work on one ID per branch and pull request.
2. Read the cited code first. Every count and line number below was correct
   at commit 360609f, and the code moves on. **Re-check the evidence
   before you change anything**, and re-count with the search given in the
   entry.
3. Check the **Confidence** line. "Read" means a reviewer opened the code and
   traced it. "Counted" means a search matched and nobody inspected each hit.
   Counted items need a first pass to separate real cases from false ones.
4. Follow the repository rules in `CLAUDE.md`: branch from `upstream/master`,
   small commits, docs in the same change, new migration files only, no new
   dependency without asking.
5. Refactors must not change behaviour. Keep the wire format, the REST API,
   the database schema and the CLI output the same unless the entry says
   otherwise. If a change is visible to users, update `docs/`.
6. Verify with the narrowest command that covers the change
   (`cargo check -p <crate>`, `cargo test -p <crate>`, `cargo lint`), then the
   workspace commands before pushing. For UI work run `npm run build` in
   `src/console`.
7. When an item is finished, mark it in the status table at the end of this
   file in the same pull request.

## How the review was done, and its limits

- Read-only. No build, no `cargo clippy`, no test run. The one exception:
  `npx tsc --noEmit` on the UI, which passed with no diagnostics.
- Size at review time: 345 Rust files and about 111,000 lines under `src/`;
  152 UI files and about 39,300 lines under `src/console/src`. At 360609f:
  619 Rust files and about 243,000 lines under `src/` (not counting
  `target/`); 302 UI files and about 75,800 lines under `src/console/src`.
- About 10 of the 55 API handler files were read in depth. The rest were
  judged by counts. Most of the 20 largest Rust files were not read in full.
- Not analysed: `.clone()` in hot paths, locks held across `await`, deep
  nesting, public items that could be private, circular imports in the UI, a
  field-by-field comparison of the UI types with the OpenAPI document.
- Counts labelled "non-test" still include inline `#[cfg(test)]` modules, so
  they overstate production use.

## Summary

The crate-level layering is clean and enforced by the compiler. The problems
sit one level down:

| Theme | Where | Items |
| --- | --- | --- |
| Business logic in HTTP handlers, concrete store exposed | `forge-server` | A1 |
| Strings and raw JSON doing the work of enums and structs | server, agent, CLI, UI | A2, A4, R1, R2, R3, R10, U5 |
| Failures hidden as empty results | server, UI | R4, U6 |
| Duplicated helpers | server, agent, CLI, UI | R6, U9 |
| Missing tooling and tests | UI, lint config, CI | R8, R9, A8, U1, U2 |
| Oversized functions and components | server, CLI, UI | R5, U4 |

Suggested order:

1. **Cheap and high value:** U1, R8, R4, R6 (the `EntityRef` constructors),
   U7 (socket leak and fetch races), R11.
2. **Medium:** A2, R2, U5, U2, U3, A3, A5, A6.
3. **Large, one feature at a time:** A1, R1, R3.

---

# Part A: architecture and patterns

## A1. Business logic lives in HTTP handlers; the concrete store is exposed

**Severity:** High. **Size:** large, done feature by feature.
**Confidence:** read for `storage.rs`, `clusters.rs`, `routing.rs`,
`sites.rs`, `settings.rs`; counted for the rest.

### Problem

`CLAUDE.md` rule 1 says services depend on ports in `forge-core` and concrete
types are wired only in `src/forge/crates/apps/forge-server/src/state.rs`. The service
crates follow it. The server crate does not:

- `src/forge/crates/apps/forge-server/src/api/` is about 32,800 lines in 75 files. All
  eleven service crates together are about 20,000 lines (their `src/`
  folders).
- `state.rs:37` declares `pub store: Store`, the concrete adapter type.
  `Services` has 72 public fields.
- `state.store` appears 619 times in the server, 493 of them under `api/`, in
  51 of the 75 handler files. Worst: `api/stacks.rs` (40), `api/services.rs`
  (33), `api/fabric.rs` (28).
- The concrete type is named outside `state.rs`: `src/alerting.rs:35` holds
  `Arc<forge_store::Store>` (and `:149` takes `&forge_store::Store`), and
  `src/access.rs:41` takes `&forge_store::Store`. `main.rs` also uses it, for
  provisioning and migration checks.
- Background loops live under `api/` and are started from `src/lib.rs:166-184`
  (`api::fabric_reconcile::run`, `api::ingress_dns::run`,
  `api::cert_renewal::run`, `api::package_updates::run`,
  `api::system_update::run`, `api::agent_updates::auto_run`).
- Coupling runs the wrong way: `jobs/node_bootstrap.rs` calls
  `crate::api::onboarding` and `crate::api::logins`;
  `agent_hub/handlers.rs` calls `crate::api::fabric`, `fabric_reconcile` and
  `logins`; `state.rs:47-53` takes four types from `api::*`, and `:862`
  calls `crate::api::deployments::effects`.
- Handler modules call each other 149 times through `super::<module>::`.
  `sites::run_as`, `sites::run_on_node`, `ingress::load_profile` and
  `routing::Resolver` act as shared services.

### Example

The first example, `install` in `api/storage.rs`, is gone: Object Storage
was removed (D-180).

`assign` in `api/clusters.rs:228-320` makes a multi-step change with a manual
compensating write (`:271-277`) and a `tokio::spawn` (`:289`).
`api/clusters.rs:203-205` deletes a profile, a fabric and a cluster as three
separate writes.

None of this can be tested without starting a full server.

### Fix

Do this in three steps, one feature at a time. Storage was removed (D-180);
start with stacks, then fabric.

1. **Move code out of `api/` (small).** Create a feature module per area
   (`fabric/`, `ingress/`, `stacks/`, `sites/`) with `http.rs` for the
   handlers and separate files for logic and reconcilers. `api/` may import
   the feature modules. Nothing outside `api/` may import `api/`.
2. **Extract a use-case type (medium).** For each feature, write a struct that
   takes `Arc<dyn Port>` values and returns `DomainResult`. Handlers shrink to
   parse, authorize, call, audit, respond. `forge-files::FileService`
   (`src/forge/crates/services/forge-files`) is the model already in the repository,
   including its in-memory fakes in `src/forge/crates/services/forge-files/src/tests.rs`.
3. **Promote and close (large).** Move the clean use-case modules to
   `src/forge/crates/services/*` crates and make `store` private on `Services`.

Record the decision in `DECISIONS.md`: either amend D-001 to allow thin CRUD
handlers that call a port directly, or commit to full extraction.

### Done when

- For the feature you moved: its handler file contains no `state.store` call,
  and the use-case type has unit tests that run without the server harness.
- `grep -rn "crate::api::" src/forge/crates/apps/forge-server/src --include=*.rs` finds no
  hit outside `api/` for that feature.
- Behaviour, REST responses and audit events are unchanged (the existing
  integration tests pass).

---

## A2. `agent.command` is an untyped JSON pipeline that every node feature edits

**Severity:** High. **Size:** medium. **Confidence:** read.

### Problem

`CLAUDE.md` rule 4 says new features are added, not edited into engines. Job
kinds obey it. Node commands do not. In
`src/forge/crates/apps/forge-server/src/jobs/agent_command.rs`:

- `parse_command` (`:59-148`) matches on `"type"` strings to build the wire
  command.
- `required_action` (`:325-369`) decides the Cedar action separately, through
  JSON pointers into the same payload. The two functions must agree by hand.
- Per-kind special cases sit in the handler: certificate attachment at
  `:303-306`; timeouts that depend on `"/command/op" == "pull"` or
  `"/command/action" == "apply"` at `:407-409`.
- Twelve server files build commands with `json!({ "type": … })` (42 sites),
  for example `api/clusters.rs:290`.
- `:396-404` re-dispatches after a restart because "commands are idempotent
  reads", but the same handler carries container remove and pull, site apply
  and fabric changes. Whether each is idempotent on the node was not verified.

### Example

To add one node command today you edit: the `prost` oneof
(`src/forge/crates/protocol/forge-proto/src/messages.rs:655-664`), `parse_command`,
`required_action`, the agent's long-running classification
(`src/forge/crates/apps/forge-agent/src/agent.rs:380-397`), the executor match
(`src/forge/crates/apps/forge-agent/src/executor.rs:137`) and the helper allow-list. If
`parse_command` and `required_action` read the payload differently, the
command is authorized as one thing and executed as another.

### Fix

1. Define one serde-tagged `NodeCommand` enum in `forge-catalog`, which
   already owns `FabricOp`, `IngressOp` and `SiteSpec`.
2. Give it methods: `required_action()`, `wait_budget()`, `is_idempotent()`,
   `into_proto()`.
3. Callers construct the enum. The job stores its serialised form, so stored
   payloads keep the same JSON shape (check with a round-trip test against
   existing payloads).
4. Keep the fail-closed default (`_ => Action::ServerCommand`).
5. Add a test that every variant has an explicit action.
6. Only re-dispatch after a restart when `is_idempotent()` is true.

Ask the `system-architect` or `rust-architect` subagent to review the design
before coding; this touches the control plane, the wire protocol and the
agent.

### Done when

- No `json!({ "type":` command construction remains in the server.
- `parse_command` and `required_action` are replaced by methods on one type.
- Adding a command means adding one enum variant plus its executor arm.

---

## A3. Process-global mutable state outside `AppState`

**Severity:** Medium. **Size:** small per item. **Confidence:** read.

### Problem

Function-local `static OnceLock<Mutex<…>>` registries hold per-server state.
The integration tests start many servers in one process
(`src/forge/crates/apps/forge-server/tests/it/main.rs`), so those servers share it. The
state is invisible in the composition root and is never reset.

Sites, all under `src/forge/crates/apps/forge-server/src/`:

- `facts.rs:45-46` and `:91-92`
- `measures.rs:21-22`
- `names.rs:746-752`
- `api/fabric_reconcile.rs:117-126`
- `api/onboarding.rs:57-58`
- `api/passkeys.rs:201`
- `api/storage.rs` is gone (Object Storage removed, D-180).

The agent has the same pattern: `src/forge/crates/apps/forge-agent/src/processes.rs:41`
keeps one process-wide `Mutex<Sampler>` for the process list. Every agent in
one process (fleet-sim runs hundreds) shares it, so their scans queue behind
each other. It belongs on the agent, like `metrics::Sampler`.

### Example

Two test servers in one binary both write node facts into the map in
`facts.rs`. A test can read facts another test's server recorded.

### Fix

Move each registry into a field on `Services`, as `telemetry`, `tunnels` and
`login_throttle` already are. One pull request per registry is fine.

### Done when

`grep -rn "static .*OnceLock" src/forge/crates/apps/forge-server/src` shows no per-server
state (constants and compiled regexes may stay), and the agent's process
sampler is a field of `Agent`.

---

## A4. Stringly-typed domain model and error signalling

**Severity:** Medium. **Size:** small per item. **Confidence:** read.
See also R2 for the wire and request side.

### Problem

- **Raw JSON in the model.** `src/forge/crates/domain/forge-core/src/model.rs` fields at
  `:940` and `:1118-1163` are `serde_json::Value` (service `spec`; fabric
  `spec`, `pins`, `leases`, `status`; cluster `profile`, `status`; site
  `config`, `edge_status`). Code probes them by key:
  `jobs/agent_command.rs:275,281` (`site.config["edges"]`, `/spec/cert_id`),
  `api/clusters.rs:334`.
- **Strings where enums belong.** `status`, `runtime` and `role` are `String`
  at `model.rs:411,553,860,938,976,978` (approval, job step, installation,
  service, service instance) and `stacks.rs:95`. The storage model with
  `topology` and `provider` is gone (D-180). `ApprovalRepository::decide_approval`
  takes `status: &str` (`ports.rs:203`).
- **A string protocol inside an error.** The MFA denial is signalled by the
  prefix `"mfa_required:"` (`src/forge/crates/services/forge-authz/src/authorizer.rs:12,111`)
  and parsed back out in `src/forge/crates/apps/forge-server/src/error.rs:94`.
- **A magic prefix on a hash field.** "This session is an API key" is encoded
  as an `apikey:` prefix on `Session.id_hash`
  (`src/forge/crates/apps/forge-server/src/auth.rs:60,243,444,526`).
- **One error type with free text.** `DomainError` carries a `String` in every
  variant; `DomainError::internal` appears about 245 times.

### Example

A typo such as `status: "deployd".into()` compiles and is stored. Renaming the
`mfa_required:` prefix in one crate silently turns the step-up prompt into a
plain 403.

### Fix

- Add `DomainError::StepUpRequired(String)` or a typed reason on `Denied`, and
  drop the prefix parsing.
- Add `SessionOrigin { Web, Bearer, ApiKey { id }, Connector }` on `Caller`.
- Turn status-like strings into serde enums with
  `#[serde(rename_all = "snake_case")]`. Stored values stay `TEXT`, so no
  migration is needed. Decide how unknown stored values are handled (error,
  not a silent default).
- Store typed `FabricSpec` and `SiteSpec` in the model instead of `Value`.

### Done when

Each converted field is an enum or struct, the JSON and database
representation is byte-for-byte the same (round-trip test), and the string
matches for it are gone.

---

## A5. Port design gaps

**Severity:** Medium. **Size:** small to medium. **Confidence:** read.

### Problem

`forge-core` has 70 traits and `forge-store` has 57 `impl … for Store`. All
are object-safe and return `DomainResult`. Keep `async_trait` while ports are
`dyn`. The gaps:

- **Read by key exists but is little used.** `SettingsRepository`
  (`ports.rs:531-540`) now has `get_setting`, and `forge-store` overrides it
  with a keyed lookup (`settings.rs:18`). Only two callers use it
  (`tag_watch.rs:174`, `privileged_approval.rs:163`). Nineteen call sites
  still call `all_settings()`; four of them scan for one key:
  `api/fabric.rs:44`, `agent_keys.rs:784`, `allowed_hosts.rs:13`,
  `analytics_tuning.rs:95`.
- **No transaction port.** Cross-repository writes in handlers are not atomic
  (see A1). Inside the adapter, transactions are used correctly.
- **Unbounded lists.** Of 34 `list_*` methods in `ports.rs`, two take a
  limit (`list_approvals`, `list_log_key_hashes`).
- **Mixed concerns.** `ServerRepository` (`:257-307`) holds node DNS labels;
  `EnrollmentRepository` (`:310-337`) holds certificate revocation;
  `SessionRepository` (`:149-158`) holds OAuth codes; `PermissionRepository`
  (`permissions.rs:243`) holds service accounts.
- **Tuple returns.** `Vec<(ServerId, String, bool)>` at `:306`;
  `Option<(Option<ClusterId>, Option<String>)>` at `:336`.
- **Long parameter list.** `begin_idempotent` (`:230-238`) takes six
  positional parameters.

### Example

Reading the fabric pool setting loads the whole settings table and filters in
Rust, on every call.

### Fix

- Use `get_setting(key)` (it exists) instead of scanning.
- Add a `Page { limit, before }` parameter to lists that grow with the fleet
  (servers, jobs, installations, applications).
- Replace tuple returns with named structs.
- Split the mixed traits when next edited, by adding a new trait (rule 4), not
  by widening one.
- For atomic multi-repository writes, design a unit-of-work port with the
  `rust-architect` subagent first.

### Done when

The four `all_settings()`-and-scan-for-one-key callers use `get_setting`; fleet-sized
lists take a limit; no port returns a bare tuple.

---

## A6. Two competing grant models

**Severity:** Medium. **Size:** medium. **Confidence:** read.
**Related security finding:** S1 (an earlier, privately tracked finding).

### Problem

- Legacy role bindings: `Services::grant` and `revoke` (`state.rs:886-896`),
  used from `api/tenancy.rs:451,495` and `bootstrap.rs:52`.
- Access profiles (D-086): `src/access.rs`, guarded by `access_lock`. It
  mirrors each role as a built-in profile (`access.rs:40-66`).
- Both are loaded at start (`state.rs:267-273`).

### Example

"Who can do X?" and "revoke everything for this user" must consult two tables
and two link mechanisms. The security review found that the legacy path skips
a privilege check the newer path enforces.

### Fix

Express a role binding as an assignment of the matching built-in profile,
behind the same REST API. Use a new migration file to convert existing rows.
Add a `DECISIONS.md` entry. Fix S1 first or in the same change.

### Done when

One grant mechanism remains in the code; the role-binding endpoints still
work for existing clients, or are removed with the docs and CLI parity list
updated.

---

## A7. Settings keys and their rules are scattered

**Severity:** Medium. **Size:** small. **Confidence:** read.
**Related security finding:** S23.

### Problem

Setting-key constants are spread across `api/agent_updates.rs:283`,
`api/fabric.rs:33`, `names.rs:354`, `bootstrap.rs:15`, with a computed key in
`api/package_updates.rs:285`. Others sit in `agent_keys.rs`,
`allowed_hosts.rs` and `analytics_tuning.rs`. The generic settings editor
keeps a reserved list by hand (`api/settings.rs:38-76`) and three hidden
prefixes (`:88-92`). A search found no `get_setting("…")` or
`set_setting("…")` call with a string-literal key; keys compared after an
`all_settings()` read were not checked.

### Example

A new feature adds a `tunnel.` key and nobody adds it to the reserved list, so
the generic editor can overwrite it without validation.

### Fix

One `settings` module with a typed registry: key, owner, reserved, hidden,
parser. The generic editor consults the registry.

### Done when

Every key the server reads is declared in one place, and the editor's reserved
and hidden lists are derived from it.

---

## A8. Inconsistent pagination and handler details

**Severity:** Medium. **Size:** small. **Confidence:** read where cited,
sampled otherwise.

### Problem

- Only audit has a keyset cursor (`api/audit.rs:51-67`). Clamps differ:
  `alerts.rs:406` (500), `audit.rs:144` (500) and `:161` (200), `jobs.rs:37`
  (none; security finding S34).
- Audit calls are manual: 308 `caller.authorize` calls against 146
  `caller.audit*` and about 31 direct audit `record` calls. Completeness
  cannot be checked mechanically.
- The `storage.rs` validate-before-authorize case is gone with Object Storage
  (D-180).
- The `Ws` extractor runs `list_workspaces` on every request (`auth.rs:401`).
- Many handlers return ad hoc `serde_json::Value` (`clusters.rs:40-44`),
  which weakens the typed OpenAPI work (D-077). See R3.
- **`GET /api/v1/servers` has no limit** (measured 2026-12-05, `develop` at
  `019d02d`, 1,000 `fleet-sim` agents on the P1 machine). One call returns
  every node, 1.1 MB, and takes about 430 ms with 1.4 cores busy, whether
  `fleet-sim` or a separate client calls it. The cost is linear in the fleet
  (p50 25 ms at 50 agents, 439 ms at 1,000). Of the handler's time, about half
  is Cedar (`Caller::can_many`: `evaluate_many`, the merged entity set and
  `resolve_many`), about 28 % `list_servers` (row decoding through sqlx's
  `Any` driver), 13 % `all_facts`, and the rest live facts and serialising.
  No query runs per row and no index is missing. The console's sidebar polls
  this endpoint, so a real fleet pays it continually.
- The per-row authorization check stays (maintainer, 2026-12-06): every node
  in the answer is checked. Paging makes it cheap, because only one page of
  rows is checked per call.

### Fix

- One `Page` query type and one response envelope. `/servers` takes it too,
  with the console asking for one page.
- Cache the workspace id in `Services`.
- Add a test that walks `openapi::ROUTES` and asserts each mutating route
  writes an audit row.
- Authorize before validating wherever a handler still does it the other way
  round (the `storage.rs` case is gone).

### Done when

List endpoints share one pagination type with one documented maximum
(`docs/src/content/docs/reference/rest-api.md`), and the audit-coverage test
exists and passes.

---

## A9. PostgreSQL is built in CI but never tested

**Severity:** Medium. **Size:** small. **Confidence:** read.

### Problem

`.github/workflows/ci.yml:151-167` only runs `cargo build --features postgres`.
The SQL discipline looks right (migrations use only `TEXT` and `BIGINT`;
PRAGMAs are confined to `src/forge/crates/adapters/forge-store/src/lib.rs:124-127`), but
rule 5 ("portable SQL") is unverified.

### Fix

Run the `forge-store` test suite against a PostgreSQL service container in CI.
Use the `ci-engineer` subagent.

### Done when

CI runs the store tests on both SQLite and PostgreSQL.

---

## A10. Smaller structural items

**Severity:** Low. Fix when the area is next reworked.

- **Crate placement.** `forge-file-gateway` sits under `apps/` but is a
  library linked by the server (`forge-server/Cargo.toml:24`).
  `forge-catalog` (about 22,600 lines of validation and specs) sits under
  `protocol/` but is domain logic. `forge-identity` contains an HTTP adapter
  (`reqwest`). `forge-s3` is gone (D-180).
- **Engine cycle.** `AgentRolloutJob`, `StackRolloutJob` and the deploy job
  get the engine through `Arc<OnceLock<Arc<JobEngine>>>`
  (`jobs/agent_rollout.rs:49`, `jobs/stack_rollout.rs:62`, `jobs/deploy.rs:73`;
  set up at `state.rs:389,590`). A small `JobSubmitter` port removes it.
- **Wide job handlers.** `NodeBootstrapJob` has 17 injected fields, `StackJob`
  14. This is a symptom of A1.
- **Clock bypasses.** `api/onboarding.rs:63`, `jobs/node_bootstrap.rs:144`,
  `src/forge/crates/adapters/forge-ssh/src/ca.rs:88` read the system time
  directly (the `forge-s3` case is gone). Elsewhere the server uses
  `clock.now()` 298 times. See also R6 (`now_ms`).
  The sign-in limiters read `Instant` too, so their windows cannot be
  tested: `LoginThrottle` (`throttle.rs`: sign-in, device codes, step-up),
  `rate_limit::Windows` (`rate_limit.rs`: password-reset requests and
  system-email test sends) and the failure counters in `challenge.rs` and
  `captcha.rs`. They take the `Clock` port in C5, not during S5's moves.
  Per-session limits, such as one step-up throttle per user across
  sessions, can then be unit tested with `ManualClock`.
- **Large pure module.** `forge-core/src/files.rs` is 1,532 lines of path
  policy. It is pure, so acceptable; it could become a module tree.

---

# Part B: Rust code smells

## R1. Errors as plain strings in the agent and catalog

**Severity:** High. **Size:** large, module by module.
**Confidence:** signatures counted; `apps.rs`, `agent.rs`, `files/mod.rs`
partly read.

### Problem

There are 559 `Result<_, String>` signatures: 374 in `forge-agent`, 70 in the
server, 81 in `forge-catalog`. Also 188 `map_err(|e| e.to_string())`. Worst
files: `forge-agent/src/files/mod.rs` (49), `apps.rs` (30),
`files/windows.rs` and `files/linux.rs` (22 each), `files/manage.rs` (20).

The workspace already has about 50 proper error types (`DomainError`,
`FileError`, `PkiError` and others). The agent has `FsError`
(`files/mod.rs:126`), used in 6 signatures, with a `From<String>` catch-all
(`:134`). Partly done since the review: the agent's `CommandError`
(`executor.rs:22`) carries an optional `RefusalCode` (`unsupported`, `busy`,
`downgrade`), sent in the new optional `CommandResult.error_code` field
(`forge-proto/src/messages.rs:1135-1143`). Not-found and denied are not codes
yet.

### Example

A file operation fails on a node. The server cannot tell "not found" from
"permission denied" from "tool missing", so it reports a generic code
(`node_error`, `file_error`, `bad_node_response`) and the operator sees only
the message text.

### Fix

1. Add an `AgentError` enum with `thiserror` (already a dependency) and a few
   kinds: `NotFound`, `Exists`, `Denied`, `Unsupported`,
   `Tool { cmd, stderr }`, `Io`.
2. Carry the kind in `CommandResult` so the server can map it to a specific
   API error. This is a wire change: make the new field optional and keep old
   agents working (agents and servers of different versions must interoperate).
3. Migrate one module at a time, starting with `files/`. Do not do a
   repository-wide style pass.

### Done when

For the module you migrated: no `Result<_, String>` remains, and the server
returns a specific error code for at least not-found and denied.

Count with: `grep -rn "Result<[^>]*, String>" src --include=*.rs --exclude-dir=target | wc -l`.

**Status (track 2, 2026-12-08):** agent part done in code: `forge-agent`
has `AgentError` (`error.rs`) with the kinds of step 1, and every module
uses it (#260, #267, #274, #279, #283, #286 and the follow-up). What is left
keeps `String` on purpose: the `CommandExecutor` trait (`forge-server`'s
tests implement it) and the wire text. Open: step 2 (a not-found and denied
`RefusalCode` in `forge-proto`, mapped by the server), which is track 1's,
and the `forge-catalog` validators, whose callers are in `forge-server`.

---

## R2. Actions, ops, statuses and OS names as strings

**Severity:** High. **Size:** medium. **Confidence:** counted, plus
`agent.rs` and the since-removed `storage.rs` read. See A4 for the model side.

### Problem

- 15 `pub action: String` or `pub op: String` fields:
  `src/forge/crates/protocol/forge-proto/src/messages.rs:778,788,825,861,986`,
  `src/forge/crates/domain/forge-core/src/model.rs:406,623,643,720`,
  `forge-server/src/jobs/stack.rs:44,52`, and request structs in
  `api/{containers,packages,services,stacks}.rs`.
- 41 `match action {` or `match op {` blocks (not each checked to be on
  string literals), for example `forge-agent/src/apps.rs:546,632`,
  `forge-server/src/jobs/app.rs:317`, `jobs/package.rs:53,132`.
- The `api/storage.rs` OS-and-runtime match and `InstallRequest` are gone
  (D-180).
- Status literals: `status: "deployed".into()` 14 times, `"pending"` 7 times,
  `.status == "installed"` 4 times, `.os == "windows"` 2 times.
- Job kinds appear twice: `fn kind() -> "agent.command"` in the handler and
  `"agent.command"` at the submit sites (4 non-test uses); `"ssh.bootstrap"`
  3 times. Partly done: 8 handlers (stack, stack rollout, swarm, docker op
  and others) already declare `pub const KIND`; 20 `fn kind` impls exist.

### Example

`forge-agent/src/agent.rs:380-384` decides whether a command runs in the
background with `c.op == "pull"`,
`matches!(a.action.as_str(), "deploy" | "follow")` and
`matches!(s.action.as_str(), "apply" | "renew")`. A new action name
silently takes the blocking path and stalls the agent's command loop.

### Fix

- Serde enums with `#[serde(rename_all = "snake_case")]` for action, op,
  runtime, topology, OS and status. The wire format stays the same. The
  long-running decision becomes an exhaustive `match`.
- For `prost` messages, keep the string on the wire and convert at the
  boundary with a fallible parse.
- Add `const KIND: &str` to each job handler and use it at the submit site.

### Done when

The 41 string matches are exhaustive enum matches, and each job kind literal
appears once.

---

## R3. Untyped JSON as the working data model

**Severity:** High. **Size:** large, endpoint group by endpoint group.
**Confidence:** counted, plus `filescmd.rs` and `service_accounts.rs` read.

### Problem

- **Server.** 141 handler signatures return `Json<Value>` (or a `Vec` of it)
  against about 163 typed `Json<T>` ones, out of 471 `pub async fn` under
  `api/`. Responses are built with `json!`, so the OpenAPI schema cannot
  describe them and a renamed field still compiles. `json!(` appears 2,052
  times in non-test files across the workspace (files outside `tests/` and
  `tests.rs`; inline test modules included), 912 of them in `forge-server`.
- **Serialise then patch.** A recurring pattern:
  `let mut v = serde_json::to_value(&x).unwrap_or_default(); v["extra"] = …`.
  Sites: `api/servers.rs:59,78`, `api/alerts.rs:75`,
  `api/names.rs:74`, `api/service_accounts.rs:295`.
- **CLI.** `rescmd.rs` has 189 `v["field"]` index expressions, `admincmd.rs`
  95, `cmds.rs` 84, `ingresscmd.rs` 71, `swarmcmd.rs` 61, `tunnelcmd.rs` 57.
  The whole CLI mentions `Deserialize` 30 times.

### Example

- At `api/service_accounts.rs:295`, a serialisation failure would return `201`
  with a body that holds only the secret, because `unwrap_or_default()` yields
  `null` and the next line adds one key.
- `forge-cli/src/filescmd.rs:667` resolves a node id with
  `["id"].as_str().unwrap_or_default()`. If the response shape changes, the id
  is empty and the CLI requests `/servers//files`.

### Fix

- Response structs with `#[serde(flatten)]` for the "struct plus extras"
  cases. Derive the schema type so OpenAPI describes them.
- Share request and response types between the server and the CLI, in a small
  crate or a module of `forge-core`. Ask before adding a crate.
- In the CLI, treat a missing required field as an error.

### Status (Dec 2026, CLI side)

The CLI builds about 60 request bodies from shared `forge-api-types` structs
(D-216), each pinned by a test first; `json!` in `forge-cli` fell from 367 to
296. Bodies with user-typed ids wait for the maintainer
(`refactor-parked.md`, "Track 2: R3 CLI bodies with typed ids"); bodies with
forge-catalog types, two shapes or non-plain data are listed there too.
Response types are not shared yet.

### Done when

For the endpoint group you converted: handlers return `Json<T>`, the OpenAPI
document describes the response, the JSON output is unchanged (snapshot or
integration test), and the CLI command for it deserialises into the shared
type.

---

## R4. Store errors swallowed into empty or default results

**Severity:** High. **Size:** small. **Confidence:** 28 sites listed by the
search under "Done when"; `service_accounts.rs` read in full.

### Problem

Server code uses `state.store.<call>().await.unwrap_or_default()` or `.ok()`.
A database failure then renders as "nothing there" and the caller gets a 200.

Sites, under `src/forge/crates/apps/forge-server/src/`:

- `api/service_accounts.rs:61-62`
- `api/servers.rs:48-49,77,80`
- `service_ports.rs:134,286`
- `api/sites.rs:488,496`
- `api/app_health.rs:275,283`
- `api/tunnels.rs:134,212,1047`
- `api/package_updates.rs:159,443`
- `health_ingest.rs:358`
- `names.rs:370`
- also `api/ingress_dns.rs:97,198`, `api/onboarding.rs:259`,
  `api/terminal.rs:219`, `api/routing.rs:322-323`,
  `api/fabric_reconcile.rs:500,529-530`

A further 47 serde calls in the server (84 in the workspace) end in
`.unwrap_or_default()` or `.ok()`. Many read stored JSON columns:
`api/sites.rs:776,868-869,876`, `api/fabric.rs:100-101,136`,
`api/routing.rs:351,370`, `names.rs:470`.

`api/idempotency.rs:157` uses `unwrap_or(u64::MAX)`, which fails closed. Leave
it.

### Example

- `api/service_accounts.rs:61-62`: a failed owner lookup shows the owner as
  inactive, and a failed token list shows 0 tokens.
- `service_ports.rs:286`: a failed SSH endpoint lookup silently becomes
  port 22.
- `api/sites.rs:488,496`: an existence check treats a store error as "not
  found".
- A corrupt JSON column reads as an empty list of targets, edges or leases,
  and the reconcile loop then acts on the empty list.

### Fix

- In handlers, propagate with `?`.
- In background loops, log the error and skip the tick. Do not proceed with
  empty data.
- For JSON columns, add typed accessors that return `DomainResult`, for
  example `site.targets()?`.

### Done when

No `state.store` call in the server ends in `.unwrap_or_default()` or `.ok()`
without a comment that says why the default is correct. Check with:
`grep -rnE "store\.[a-z_]+\(.*\)\.await\.(ok\(\)|unwrap_or_default\(\))" src/forge/crates/apps/forge-server/src`.

---

## R5. Oversized functions and long parameter lists

**Severity:** Medium. **Size:** small to medium per function.
**Confidence:** `filescmd.rs:650` read to line 840 at review time; the
since-removed `storage.rs:425` read in full; the rest measured by a rough line
counter (re-measured at 360609f by brace matching).

### Problem

Largest files (lines):

| Lines | File |
| --- | --- |
| 1532 | `src/forge/crates/domain/forge-core/src/files.rs` |

`forge-files/src/lib.rs` (1,456) was split into a folder per use case in
refactor step C1.

The files in the review's table that dropped out are still large:
`filescmd.rs` 1,355, `agent/files/mod.rs` 1,380,
`forge-catalog/src/lib.rs` 1,259, `tunnelcmd.rs` 1,279, `api/mcp.rs` 1,190. `api/storage.rs` is gone (D-180).

Done in C2 (track 2, Dec 2026): `forge-cli`, `forge-catalog` and
`forge-file-gateway` have no file over 500 production lines; each oversized
file is a folder with one file per concern. `filescmd::run` now dispatches the
`roots`, `trash` and `sftp` arms to their own files, and `integration` is one
match per group file. `forge-agent`'s files are split in S14.

Longest functions (approximate):

| Lines | Location | Verdict |
| --- | --- | --- |
| 695 | `forge-server/src/state.rs:171 build` | Composition root; not read |
| 600 | `forge-cli/src/filescmd.rs:670 run` | Refactor |
| 504 | `forge-catalog/src/integration.rs:50 integration` | Static data table; leave |
| 434 | `forge-cli/src/rescmd.rs:947 services` | Not read (the review's `rescmd.rs apps` no longer exists) |
| 393 | `forge-server/src/api/mod.rs:140 router` | Route table; leave |
| 335 | `forge-server/src/install/mod.rs:237 render_script` | Not read |
| 311 | `forge-server/src/main.rs:46 main` | Not read |
| 263 | `forge-catalog/src/apps.rs:650 validate` | Not read |
| 209 | `forge-cli/src/cmds/nodes.rs:133 nodes` | Not read |
| 199 | `forge-cli/src/tunnelcmd.rs:385 resolve` | Not read |
| 198 | `forge-server/src/service_ports.rs:115 catalogue` | Not read |

Gone since the review: `forge-catalog/src/sites.rs directive_names` and
`api/storage.rs install` (D-180).

Thirteen functions carry `#[allow(clippy::too_many_arguments)]`, for example
`forge-server/src/stacks.rs:365,396`, `forge-server/src/update.rs:456`,
`forge-files/src/service/read.rs:14`, `forge-files/src/service/roots.rs:75`, `api/tunnels.rs:403`,
`api/stacks.rs:78`, `api/fabric_reconcile.rs:360`. The review's
`api/storage.rs vault_credential` and `api/applications.rs` cases are gone.

Signatures with two or more `bool` parameters include
`forge-cli/src/updatecmd.rs:194 run(g, check, yes, allow_downgrade)`,
`forge-server/src/auth.rs:507 token_mfa(mfa_required, elevated, allow_elevated)`
and `Fs::open_write(path, create, truncate)` (`forge-agent/src/files/mod.rs:172`).

### Example

`filescmd.rs:670 run` is one `match` with an inline arm per subcommand. Each
arm repeats `let id = node_id(&mut api, &node).await?;`. The upload arm
(from line 810) inlines chunking, hashing, progress and abort cleanup.

### Fix

- `filescmd.rs`: one function per subcommand; resolve the node once.
- Replace long parameter lists with a parameter struct. Replace paired `bool`
  parameters with an options struct or an enum.

### Done when

The refactored function is under about 80 lines, its
`too_many_arguments` allow is gone, and behaviour is unchanged.

---

## R6. Copy-pasted helpers

**Severity:** Medium. **Size:** small. **Confidence:** definitions listed by
search; the `enc` bodies confirmed identical.

### Problem

| Helper | Copies | Where |
| --- | --- | --- |
| `server_ref(ServerId) -> EntityRef` | 13 | `api/{agent_updates,container_telemetry,docker,docker_resources,ingress,logins,names,packages,servers,sites,telemetry,terminal,tunnels}.rs` |
| `ws_ref` | 12 | `api/{access,alerts,certificates,notifications,registries,service_accounts,settings,silences,sites,tunnels,webhooks}.rs`, `forge-alerts/src/notify/people.rs:38` |
| `cluster_ref` | 3 | `api/{clusters,fabric,ingress}.rs` |
| `enc` (URL-encode) | 6 | `forge-cli/src/{admincmd,alertscmd,apicmd,cmds,filescmd,rescmd}.rs` (plus one in `forge-agent/src/docker_ops.rs:23`) |
| `write_private` | 6 | `forge-ssh/src/ca.rs:115`, `forge-agent/src/fabric.rs:85`, `forge-agent/src/stacks.rs:231`, `forge-cli/src/ctx.rs:123`, `forge-file-gateway/src/lib.rs:79`, `forge-secrets/src/provider.rs:95` (public); four different error types |
| `now_ms` | 9 | agent `files/mod.rs:403`, `health.rs:985`, `self_update.rs:81`, `tunnel.rs:176`, `node_analytics.rs:23`, `log_listener.rs:232`; `forge-cli/src/api.rs:117`, `forge-cli/src/history/mod.rs:219`; `api/onboarding.rs:62` (returns `u64`, the others `i64`). All bypass the `Clock` port |
| `valid_name` | 8 | Different rules under one name: `api/clusters.rs:21`, `api/tenancy.rs:24`, `api/projects.rs:24`, `api/service_accounts.rs:45`, `forge-catalog/src/names.rs:82`, `forge-catalog/src/health.rs:377`, `forge-cli/src/ctx.rs:51`, `forge-agent/src/files/windows.rs:42` |
| `load_or_create(path)` | 7 | Key-file types: `forge-ssh/src/ca.rs:46`, `agent_keys.rs:348`, `forge-file-gateway/src/lib.rs:50`, `forge-secrets/src/provider.rs:42`, `forge-audit/src/signer.rs:32`, `forge-pki/src/ca.rs:111`, `forge-proto/src/signing.rs:41` |
| `sha256_hex` | 3 | `forge-server/src/update.rs:258`, `forge-sdk/src/release.rs:52`, `forge-secrets/src/crypto.rs:29` (the `forge-s3` copy is gone) |
| `internal(e) -> ApiError` | 3 | `api/service_ports.rs:16`, `api/stacks.rs:36`, `api/tunnels.rs:304` |

### Example

Eight functions are called `valid_name` and apply different rules. A reader
who knows one assumes the others behave the same.

`write_private` matters for security: the review found one secret-file writer
that sets the mode after creating the file (S13). One correct implementation
removes that class of mistake.

### Fix

- Add `EntityRef::server(id)` and `EntityRef::workspace(id)` constructors in
  `forge-core` (and `EntityRef::cluster`). That deletes 28 functions.
- One `enc` in `forge-cli/src/api.rs`.
- One `write_private` and one `sha256_hex`, both already in `forge-secrets`.
  Check crate dependencies still point inward before reusing them from an
  adapter.
- Rename each `valid_name` by what it validates (`valid_cluster_name`,
  `valid_service_account_name`, …), or share one rule where the rules are
  meant to match.
- Replace `now_ms` with the `Clock` port in the server; in the agent and CLI,
  keep one helper per crate.

### Progress

- `server_ref`, `ws_ref` and `cluster_ref`: replaced by `EntityRef::server`,
  `EntityRef::workspace` and `EntityRef::cluster` (`forge-core/src/entity_refs.rs`).
- `enc`: one definition in `forge-cli/src/encode.rs` (not `api.rs`, which is
  over the size limit); the agent keeps its own.
- `write_private`: one per crate. The agent's two copies (`fabric.rs`, the
  stricter `stacks.rs` one) became `forge-agent/src/private_file.rs`, which
  every agent caller uses. The other crates keep their own: their contracts
  differ (`create_new` for keys, truncate for config), and sharing one would
  point adapters at a service crate.
- `sha256_hex`: forge-server's wrapper is gone; it calls `forge_sdk` directly.
- `valid_name`: renamed by what each checks: `valid_cluster_name`,
  `valid_tenancy_name` (tenants and environments), `valid_project_name`,
  `valid_service_account_name`, `valid_context_name` (CLI),
  `valid_dns_name` and `valid_check_name` (catalog), `valid_windows_name`
  (agent). The rules differ on purpose, so none are shared.
- `now_ms`: one per crate (`forge-agent/src/node_analytics.rs`,
  `forge-cli/src/api.rs`). The server's onboarding log takes the time from the
  `Clock` port, as does the node bootstrap job's log, which read the system
  clock inline.
- `internal`: `ApiError::internal` (logs, answers "internal error") replaces the
  `service_ports` and `tunnels/targets` copies; `access.rs` calls
  `DomainError::internal`. The stacks API's helper shows the error to the
  client, a different contract, so it is now `internal_with_detail`.
- `load_or_create`: already one per crate (seven crates).

### Done when

Each helper in the table has one definition per crate at most, and
`valid_name` no longer names two different rules.

---

## R7. Blocking I/O inside async functions

**Severity:** Medium. **Size:** small. **Confidence:** per-file counts; the
`apps.rs` helpers and the `update.rs` line list read.

### Problem

- `forge-server/src/update.rs:457 apply` is `async` and calls `std::fs::*` and
  `std::process::Command::output()` three times (lines 510, 523, 539) to run
  the new server binary. That blocks a runtime worker thread for the length of
  a migration check.
- `forge-agent/src/apps.rs` has 41 async functions, 45 `std::fs` calls and
  three `spawn_blocking` calls (`:528,1096,1571`) that cover only some of
  them. `stacks.rs` (13 `std::fs` calls), `sites.rs` (22) and `fabric.rs` (8)
  have no `spawn_blocking`. Practical impact is limited: long-running agent commands
  run in a spawned task and some of this runs in the helper process.

### Fix

- Wrap `update::apply` in `spawn_blocking`, or use `tokio::process`.
- In the agent, follow the pattern `files/mod.rs:304` already uses: sync file
  system calls only inside `spawn_blocking`.

### Done when

`update::apply` makes no blocking call on a runtime thread.

---

## R8. Lint policy and the code disagree

**Severity:** Medium. **Size:** small. **Confidence:** config read; offenders
counted.

### Problem

`src/forge/Cargo.toml:121-130` sets `unsafe_code = "deny"` and clippy `all`,
`unwrap_used`, `dbg_macro`, `todo` at warn. There is no `clippy.toml`.

- `CLAUDE.md` bans `expect()` outside tests, but `clippy::expect_used` is not
  enabled. The review's one suspected non-test use,
  `src/forge/crates/adapters/forge-ssh/src/ca.rs:156`
  (`.expect("signed by the CA and currently valid")`), is inside the
  `#[cfg(test)]` module (`:134`). A search of non-test code (before the first
  `#[cfg(test)]`, outside `tests/` and `tests.rs`) finds only
  `src/forge/crates/services/forge-secrets/src/crypto.rs:16`, which is allowed
  and justified; the other hits are methods named `expect` (see R13).
- Tests avoid `unwrap_used` in two ways: 255 attributes that allow
  `clippy::unwrap_used` (153 item-level `#[allow(clippy::unwrap_used)]`, 97
  file-level `#![allow(clippy::unwrap_used)]`, 5 combined with another lint:
  three file-level and one item-level with `clippy::expect_used`, one
  file-level with `dead_code` in `forge-server/tests/common/mod.rs:3`), and
  108 workarounds across 37 files of the form
  `.unwrap_or_else(|e| panic!("{e}"))` or `.unwrap_or_else(|| unreachable!())`
  (search `unwrap_or_else\(\|[a-z_]*\| *(panic|unreachable)!`; every
  sampled hit is test code). Most are in `forge-cli/src/notifycmd/tests.rs` (24),
  `forge-server/src/install/mod.rs:765-946` (15), `forge-cli/src/silencecmd.rs`
  (8), `forge-server/src/challenge.rs:141-195` (7),
  `api/schema_types.rs:237-276` (4) and `api/mcp/tests.rs:39-84` (4).

### Fix

1. Add `#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]`
   once per crate root.
2. Delete the 255 per-module allows and the 108 workarounds (use plain
   `unwrap()` in tests).
3. Enable `expect_used = "warn"` in `[workspace.lints.clippy]`.
4. Fix or justify what the new lint reports. CI runs clippy with
   `-D warnings`, so the workspace must be clean in the same change.

### Done when

`cargo lint` passes with `expect_used` enabled, and
`grep -rn "clippy::unwrap_used" src --include=*.rs --exclude-dir=target | wc -l`
equals the number of crates that need it (the narrower
`allow(clippy::unwrap_used` pattern misses the `dead_code` combination).

---

## R9. Tests with fixed sleeps and duplicated helpers

**Severity:** Medium. **Size:** small. **Confidence:** eight sites read in
context.

### Problem

`CLAUDE.md` says tests poll with deadlines and never use fixed sleeps. Most of
the 61 `sleep` calls under `tests/` folders are inside poll loops, which is
fine. These are fixed sleeps:

- `forge-server/tests/it/agent_rollout.rs:105,194,259`: 500 ms after stopping
  an agent; `:366`: 300 ms after restarting one.
- `forge-server/tests/it/alerts.rs:189`: 5 s.
- `forge-server/tests/it/device_login.rs:67,119`: 5 s each, honouring the
  client poll interval.
- `forge-server/tests/it/sftp.rs:426`: 300 ms, then asserts the session is not
  closed.
- `src/forge/crates/services/forge-jobs/tests/engine.rs:225`: 400 ms waiting for a lease to
  expire.
- `forge-server/tests/it/agent_binary_smoke.rs:110`: 5 s "stays up" check.
  Defensible as a negative assertion; leave it with a comment.

Wait helpers are duplicated: `wait_status` (`agent_link.rs:53`), `wait_online`
(`tunnels.rs:54`), `wait_for` (`alerts.rs:15`, `alert_templates.rs:20`,
`silences.rs:83`, `notifications.rs:134`), `wait_all`
(`service_files.rs:62`), `wait_closed` (`sftp.rs:325`), `wait_for_status`
(`engine.rs:165`). The `object_storage.rs` copy is gone. `enroll_agent` is
defined in both `agent_rollout.rs:14` and `sftp.rs:57`. `tests/common/mod.rs`
only has `wait_job` (`:234`).

Some tests cover several behaviours: `files.rs:166` (273 lines), `scale.rs:48`
(242), `mcp.rs:137` (194), `stacks.rs:88` (185).

### Fix

- One generic `wait_for(what, deadline, f)` and one `enroll_agent` in
  `tests/common`.
- Make the device-login poll interval configurable in tests.
- Use the test clock (`ManualClock`) for the lease-expiry test.
- Split the giant tests when you next touch them.

Use the `test-engineer` subagent.

### Done when

No fixed sleep remains outside a poll loop, except the one commented negative
assertion.

---

## R10. Audit action names and error codes are free-form strings

**Severity:** Medium. **Size:** small. **Confidence:** counted, samples read.

### Problem

- About 130 distinct audit action literals at `caller.audit("…")`,
  `audit_denied` and `require_mfa` call sites, plus 30 `AuditEvent::new`
  sites in the server (37 in the workspace). Success and denial repeat the
  literal: `"server.revoke"` at `api/servers.rs:208,227`;
  `"names.suffix.update"` at `api/names.rs:253,266,281`.
- About 41 distinct error codes in `ApiError::new(status, "code", …)`.
  `"throttled"` appears 17 times and `"step_up_required"` 12 times in the
  server.

### Example

A typo in one of two matching audit literals means the success and the denial
of one operation are recorded under different names, and a search of the audit
log misses half.

### Fix

- A `mod audit_actions` of constants, or an enum with `as_str`. The docs page
  that lists audit actions can then be checked against it.
- `ApiError::throttled()` and `ApiError::step_up_required()` constructors
  beside the existing `bad_request` and `not_found`.

### Progress

- Done in C3. `forge-core/src/audit_actions.rs` holds the 176 audit action
  names used by `forge-server`, `forge-files`, `forge-file-gateway` and
  `forge-plugin-host`; every call site uses the constant. The two older
  constants for the same strings (`AUDIT_REMOVED`, `AUDIT_DEPLOY`) are now
  aliases of it.
- `forge-server/src/error_codes.rs` holds the 50 API error codes;
  `ApiError::throttled` and `ApiError::step_up_required` replace the repeated
  `ApiError::new(…, "throttled" | "step_up_required", …)` calls.

### Done when

Audit action names and error codes are each defined once.

---

## R11. A test asserts against a route that does not exist

**Severity:** Medium. **Size:** small. **Confidence:** read.
**Related security finding:** S19.

### Problem

`api/idempotency.rs:272` checks `"/api/v1/api-keys/token"`. The real routes
are `/api-keys` and `/api-keys/{id}` (`api/mod.rs:361-362`). The test passes
only because the path contains the substring `token`. Secret-bearing routes
were identified by substring (`"token"`, `"grant"`, `"reveal"`), not by a
marker on the route.

### Fix

Tag secret-bearing routes in the route table (`build_routes.rs` already
generates route metadata) and make the test iterate real routes. Fix S19 in
the same change.

### Done when

The test fails if a route that returns a `secret` field is compressible, or
if a reveal, sign-in or token path is stored for `Idempotency-Key` replays.
A one-time secret returned at creation (a new API, log or webhook key, an SSH
certificate) is still stored, sealed with the vault key, for its owner's
replay (D-074).

### Progress

Done. `secret_bearing_routes_are_never_compressed` walks every route in the
OpenAPI document, follows typed answers into their schemas for secret field
names, and checks a declared `SECRET_ROUTES` list (each entry must be a real
route) for answers the schema does not show. It found four routes sent
compressed: `POST /api-keys`, `POST /webhooks`, `POST /webhooks/{id}/rotate`
and `POST /tunnels/{id}/ssh-cert`. They (and `/log-keys`) are now never
compressed (`NO_COMPRESSION_REPLAYABLE`). They stay replayable: a one-time
secret is stored sealed for its owner by design (D-074, covered by the
`idempotency` integration test); the Done-when above says so.
`secret_bearing_paths_are_not_stored` now names real routes. A marker in
`build_routes.rs` was not added: most of these answers are untyped, so the
list is the marker until C4 types them.

---

## R12. Per-row store and authorize calls in list endpoints

**Severity:** Medium. **Size:** small per endpoint. **Confidence:** rough
search; `service_accounts.rs` read. Not checked: whether the authorization
engine caches per request. If it does, the `can` loops are cheap.

### Problem

- `api/service_accounts.rs:81-91`: three queries per account.
- Per-row `caller.can(...)` although `can_many` exists and 17 handler files
  use it: `api/clusters.rs:56`, `api/jobs.rs:41`, `api/stacks.rs:142` (plus
  `list_nodes` per stack at 145), `api/tenancy.rs:110,395`,
  `api/telemetry.rs:128,163` (plus `get_ssh_endpoint` per server at 167),
  `api/tags.rs:104`, `api/ingress.rs:341`. `api/access.rs` now uses
  `can_many` (`:387`); `api/applications.rs` is gone.
- Per-row lookups: `api/fabric.rs:79`, `api/terminal.rs:225`,
  `service_ports.rs:134,286`, `health_ingest.rs:361`, and a per-stack
  `get_revision` in `names.rs:451` (`names.rs` now reads services in one batch
  at `:418`). The `api/storage.rs` cases are gone.

### Fix

Move to `can_many`. Add batch store methods (`get_users(&[id])`,
`ssh_endpoints_for(&[id])`) as new port methods.

### Done when

The listed endpoints make a constant number of store calls regardless of row
count. Measure before and after if you claim a speed-up.

---

## R13. Low-impact Rust items

Fix when you are in the file.

- **Dead-code allows.** `api/schema_types.rs:9` has a file-wide
  `#![allow(dead_code)]`; `api/audit.rs:30` and
  `forge-agent/src/service/mod.rs:72` have item-level ones (not opened).
- **Misplaced comment.** `forge-agent/src/agent.rs:398-400` describes
  cancelling a background operation but sits above the tunnel-open block. The
  cancel code is at line 458.
- **"Legacy" paths.** `forge-agent/src/apps.rs` (10 mentions, including
  `rename_legacy` at line 218), `forge-cli/src/main.rs` (2). Counted only.
  The `forge-catalog/src/storage.rs` and `jobs/storage.rs` cases are gone
  (D-180). Check whether the remaining migration paths can be retired.
- **Unbounded channels.** `forge-agent/src/agent.rs:154` for background
  results; two more for log lines in `helper.rs:749` and
  `bin/forge-agent-helper.rs:511`.
- **Ignored mutex poisoning.** `agent.rs:459,502,514` use
  `self.running.lock().ok()` or `if let Ok(..) = running.lock()`. After a
  panic, cancel silently reports `cancelled: false`.
- **Dropped task handles.** 72 `tokio::spawn` calls in statement form in
  non-test workspace code (22 in `forge-server` and `forge-file-gateway`),
  outside the tracked background loops (for example in
  `api/system_update.rs`, `api/fabric.rs`, `api/clusters.rs`,
  `forge-file-gateway/src/lib.rs`). A panic in those tasks is lost. Not
  opened individually; the review's 31 used a narrower, unstated scope.
- **Store layer.** `row.rs:38 u32_col` clamps an out-of-range value to
  `u32::MAX` silently. `NodeRole::parse` and `AgentStatus::parse`
  (called at `servers.rs:17,23`, defined at `forge-core/src/model.rs:161,191`)
  map unknown values to `Pending` and `Worker` (read at 360609f).
  Each list method duplicates its query for `Some(workspace)` and `None`
  (`servers.rs:97-106`, `alerts.rs:194-200`; `object_stores.rs` is gone).
- **Naming.** `api/service_accounts.rs:302 revoke_token` authorizes
  `Action::UserManage` (`:308`) while every other mutation in the file uses
  `AccessManage`; confirm which is intended and document it.
  `service_accounts.rs:290` writes both `"token"` and `"token_id"` with the
  same value. `list_servers(org: Option<WorkspaceId>)` still names the
  parameter `org` (`forge-store/src/servers.rs:97`, `ports.rs:262`; `auth.rs`
  uses `org` for the audit parameters at `:177,201`).
  `forge-server/src/tunnels.rs:321` has a method named `expect`, which reads
  like `Option::expect` at `api/tunnels.rs:921` (also
  `container_exec.rs:293`). `ServiceAccount.created_by`
  (`forge-core/src/permissions.rs:144`) is a `String` where a typed id
  exists.

### Progress

Done for the items that are fixes; the rest are recorded here for later.

- Fixed: the misplaced cancel comment in `agent.rs`; the cancel map
  recovers a poisoned lock (`PoisonError::into_inner`) instead of reporting
  `cancelled: false`; `u32_col` returns an error for an out-of-range value
  instead of clamping; `org` parameters renamed `workspace` (ports, store,
  `Caller::audit*`); `Tunnels::expect` renamed `expect_dial`.
- Already done before R13: the dead-code allows carry reasons;
  `NodeRole::parse` and `AgentStatus::parse` return `Option` and unknown
  values are errors (`enum_col`).
- Left for later, each needing more than a local edit: unbounded channels and
  dropped `tokio::spawn` handles (behaviour under load; C4 or a later pass),
  the legacy migration paths in `apps.rs` (retiring them needs a supported
  upgrade floor), duplicated list queries per workspace filter (R12), typed
  `ServiceAccount.created_by` (C4).
- `revoke_token` keeps `UserManage` (maintainer, 2026-12-04): revoking a
  token must not need MFA, and `access.manage` is under the MFA guardrail. A
  comment on the authorize line says so. Built-in roles hold both actions
  (platform and workspace admins). A custom access profile can hold
  `access.manage` without `user.manage`, and can then issue a token it cannot
  revoke. Reported; roles and policies unchanged.
- The token audit details are tracked separately (`token` kept, the duplicate
  `token_id` dropped from the create record).

---

# Part C: the web console (`src/console`)

UI metrics at commit 360609f (review-time value in brackets):

| Metric | Value |
| --- | --- |
| Files over 400 lines / over 600 lines | 57 / 25 (31 / 11) |
| Test files, test runner, ESLint config | 0 / none / none |
| `any` (real uses) | 0 (1; `AppEditor.tsx` is gone) |
| `as unknown as` / `as never` | 6 / 7, all 7 in `Alerts.tsx` (3 / 10) |
| `eslint-disable` comments | 23, 20 of them `react-hooks/exhaustive-deps` (23 / 21) |
| `useState` / `useReducer` | 794 / 0 (657 / 0) |
| `useEffect` | 108 (107) |
| `useQuery` + `useMutation` sites | 184; 43 outside `src/api/` (138; 61) |
| `queryKey:` literals / outside `src/api/` / distinct string first segments | 224 / 64 / 56 (167 / 79 / 68) |
| `key={i}` | 46 (37) |
| Native `confirm()` | 3 |
| Files touching `localStorage` directly | 15 (12) |

Use the `ui-engineer` subagent for UI work.

## U1. No ESLint, yet 20 suppressions of a rule nothing enforces

**Severity:** High. **Size:** small to set up, medium to clean.
**Confidence:** read.

### Problem

`src/console/package.json` has no ESLint dependency and no `lint` script, and there
is no config file. CI (`.github/workflows/ci.yml:201-212`) runs only
`npm ci && npm run build` and `npm audit`. The 108 `useEffect` calls have no
`exhaustive-deps` or `rules-of-hooks` check. The 20
`eslint-disable… react-hooks/exhaustive-deps` comments suppress a check that
does not run.

### Fix

1. Ask the owner before adding the dev dependencies (`eslint`,
   `typescript-eslint`, `eslint-plugin-react-hooks`; all MIT). Run them past
   the `dependency-auditor` subagent.
2. Add `npm run lint` and wire it into CI.
3. Add an unused-exports check (`knip` or an ESLint rule). Of the three dead
   exports the review found, `useAudit` and `CLUSTER_ITEMS` are gone;
   `ActivityIcon` (`src/app/nav.ts:226`) is still exported and used nowhere.
   Delete it.
4. Revisit each suppression. Most disappear with U4.
5. Update `docs/src/content/docs/development/ui.md` and `contributing.md`.

### Done when

`npm run lint` passes in CI and every remaining suppression has a comment
that says why.

---

## U2. No tests

**Severity:** High. **Size:** medium. **Confidence:** read.

### Problem

No `*.test.*` or `*.spec.*` file, no test runner.

### Fix

Ask before adding `vitest` (MIT). Start with pure logic, which needs no
browser:

- `toComposeYaml`, `fromComposeYaml` in
  `src/components/service-editor/yaml.ts:22,68` and `parseDotenv` in
  `src/components/service-editor/sections.ts:396` (`AppEditor.tsx` is gone)
- `toWire`, `fromWire`, `relName` in `src/pages/Dns.tsx:51-77`
- `src/components/health/model.ts` (412 lines of draft, policy and YAML
  conversion)
- `src/components/stacks/diff.ts`
- subnet maths in `components/fabric/FabricForm.tsx:69-102`
- the normalizers in `src/api/hooks.ts` (`normalizeLines` at `:281`,
  namespaces, onboarding nodes)
- `bytes`, `duration`, `ago` (`components/ui.tsx:16,47,58`), `bytesRate`
  (`components/Traffic.tsx:48`)
- step-up retry in `src/api/client.ts:50-51`
- chunked upload and resume in `src/api/files.ts` (from `:242`)

Then a few browser smoke tests for the riskiest flows: login with MFA step-up,
file edit with a conflict, stack deploy, add node.

### Done when

`npm test` runs in CI and covers the listed pure functions.

---

## U3. The data layer is only half centralised

**Severity:** High. **Size:** medium. **Confidence:** read.

### Problem

Every request goes through `src/api/client.ts`, which is good. The layer above
it is inconsistent:

- **Queries defined in components.** 43 of 184 query and mutation sites live
  outside `src/api/`, with inline URLs and inline response types.
  `components/ingress/ProfileEditor.tsx:120` carries a multi-line anonymous
  response type inside the `post<…>` call (the `Endpoints.tsx` one is gone).
- **The same query defined in several places.** `["certificates"]` has 5
  literal occurrences: `components/ingress/Certificates.tsx:88,97`,
  `components/stacks/StackDialogs.tsx:263`,
  `components/alerts/RuleDialog.tsx:767` and `api/ingress.ts:561`.
  `["sites"]` is now keyed in `api/ingress.ts` (`ingressKeys`, `:556`), with
  literal copies left at `Certificates.tsx:106` and `api/stacks.ts:729`.
  `["users"]` is in `hooks.ts:250` and `ConnectedApps.tsx:58`. The fabric
  query is defined once (`api/fabric.ts:21`, `fabricKeys`), but
  `components/cluster/ClusterNetworkTab.tsx:37,48,70,464` still invalidates a
  literal `["fabric", clusterId]`.
- **Key factories per domain, no shared one.** Ten `…Keys` objects exist
  (`fleetKeys` in `hooks.ts:88`, `ingressKeys`, `auditKeys`, `swarmKeys` and
  others in their `src/api/<domain>.ts`). 56 distinct string first-segments
  remain in literals. `components/files/GrantList.tsx:307-308` has to know
  both `["file-grants"]` and `["all-file-grants"]`.
- **Three invalidation styles.** `useAction(fn, keys)` (`hooks.ts:360`, 131
  uses) is the good one and is now exported; `api/stacks.ts:577` keeps a
  second, private `useAction`. There are also 34 hand-written `useMutation`
  calls and a string loop at `components/setup/ClusterWizard.tsx:125`. The
  WebSocket handler (`hooks.ts:568-592`) hard-codes a further key list.
- **Server state in `useState` + `useEffect`.** See U7.

### Example

One cache key, `["certificates"]`, holds data with different guarantees
depending on which component fetched first. A typo in a key string silently
breaks invalidation, and the page shows stale data after a mutation.

### Fix

1. Add `src/api/keys.ts` as a key factory.
2. Move the certificates, sites, fabric, settings, API keys, tags and vault
   queries into `src/api/<domain>.ts`. Split `hooks.ts` (1,543 lines) by
   domain, as `files.ts`, `stacks.ts` and `ingress.ts` already are.
3. Use the exported `useAction` for every mutation.
4. Make the WebSocket invalidation table reference the key factory.

### Done when

No `useQuery` or `useMutation` call exists outside `src/api/`, and no
`queryKey` string literal exists outside `src/api/keys.ts`.

---

## U4. Oversized components with one `useState` per field

**Severity:** High. **Size:** medium per component. **Confidence:** read.

### Problem

- `FileExplorer`, `src/pages/Files.tsx:87-636` (about 550 lines, 14
  `useState`)
- `Dns`, `src/pages/Dns.tsx:80-435` (about 355 lines, 11 `useState`)
- `Assisted`, `src/pages/AddNode.tsx:173-477` (about 300 lines, 14
  `useState`)
- `InstallStoreDialog` (`StoreDialogs.tsx`) and `ApplicationDetail.tsx` are
  gone (D-180 and the move to services).

Most `useState` per file: `components/stacks/StackDialogs.tsx` 26,
`components/files/ManageDialogs.tsx` 24, `Dns.tsx` 22, `AddNode.tsx` 22,
`NewContainer.tsx` 21, `Files.tsx` 19, `GrantList.tsx` 18,
`FilePanels.tsx` 18.

Dialogs are always mounted, and a `useEffect(…, [open])` resets every field by
hand: 12 effects list `open` in their dependencies, 3 with a suppression
(search `}, [… open …]);`). Examples: `components/setup/ClusterWizard.tsx:35-48`
(10 setters), `components/node/MoveClusterDialog.tsx:31-37`,
`components/node/NodeDialogs.tsx:44,145`, `Dns.tsx:572-577,658`, and
`Dns.tsx:456-469`, which resets on `[rec, editing, zone]`.

### Example

A developer adds a field to a dialog and forgets the matching setter in the
reset effect. The next time the dialog opens, it shows the previous value.

### Fix

- Render dialogs conditionally (`{open && <XDialog/>}`) or key them
  (`key={openCount}`), so the initial state is the reset. That deletes the
  effects and most suppressions.
- Hold form state as one object. The review's model, `InstallForm` and
  `set(partial)` in `StoreDialogs.tsx`, went with Object Storage. Apply the
  pattern to `Assisted`, `RecordDialog` and `NewContainer`. A small
  `useForm(initial)` helper is enough; do not add a form library.
- Split `FileExplorer` into a selection-and-actions hook, a toolbar and a
  listing.
- Move the DNS wire helpers and the three DNS dialogs into `components/dns/`.

### Done when

The component is under about 250 lines, has no reset-on-open effect, and
behaves the same in both themes and at narrow widths (check it in the running
app).

---

## U5. Hand-written types with no link to the server's OpenAPI document

**Severity:** High. **Size:** medium. **Confidence:** read. Not verified:
whether the types have already drifted from the server.

### Problem

The server serves `GET /api/openapi.json`
(`src/forge/crates/apps/forge-server/src/api/mod.rs:449`). The UI never uses it.
`src/api/types.ts` (1,059 lines) is maintained by hand, and about 286 more
top-level `interface` and `type` declarations sit outside `src/api/`.

Duplicates already exist on the client:

- `Site` and `EdgeCert`: fixed. Each is declared once, in `api/ingress.ts:335,364`.
- `Capabilities`: `types.ts:282` and `ProcessPanel.tsx:46`
- `Revision`: `api/files.ts:87` and `api/stacks.ts:142`
- `DiffLine`: `health/model.ts:383` and `stacks/diff.ts:3`

Some hooks defend themselves with `get<unknown>` plus a normalizer. Others
trust `get<T>` unchecked: `useClusters`, `useServers`, `useBindings`
(`hooks.ts:192-196,251`).

### Fix

- Preferred: generate types from the spec with `openapi-typescript`
  (dev-only, MIT; ask first) into `src/api/schema.d.ts`, and make `types.ts`
  re-export or alias them. This depends on R3: endpoints that return
  `Json<Value>` have no schema to generate from.
- Otherwise: a CI check that compares the spec's schema names and fields with
  `types.ts`.
- The ingress types are already in `src/api/ingress.ts`; delete the other
  duplicates the same way.

### Done when

No type is declared twice, and CI fails when a server response type changes
without the UI type changing.

---

## U6. Loading and error handling differs per page

**Severity:** Medium. **Size:** small. **Confidence:** examples read; page
counts are search results (some pages delegate to child components).

### Problem

16 of 45 pages never use `ErrorNote`, and 12 never use `Skeleton`. These hide
a failed request as an empty state:

- `Dns.tsx:82-83` (`useServers().data ?? []`)
- `components/ingress/Endpoints.tsx:63-65` (`.data ?? []` on certificates,
  servers and clusters)

The review's `Alerts.tsx` case is fixed: a failed rules query now shows
`ErrorNote` (`Alerts.tsx:304-305`).

`retry: false` appears 61 times beside the default of 3 retries, with no
stated rule.

### Fix

A small `<QueryState q={…} empty={…}>` wrapper, or a `useList(q)` helper that
returns `{rows, loading, error}`, used by every table page. Decide the `retry`
default once in `src/main.tsx:19`.

### Done when

A failed list request shows an error on every table page, not an empty state.

---

## U7. Hook bugs and derived-state effects

**Severity:** Medium. **Size:** small each. **Confidence:** read.

### Problem and fix, per site

- **Socket leak.** `src/api/hooks.ts:594-604`: the reconnect `setTimeout` is
  not cleared in cleanup, and `connect()` does not check `closed`. Signing out
  while disconnected opens a socket that never closes. Fix: store the timer
  id, clear it in cleanup, return early in `connect` when `closed`.
- **Unguarded parse.** `hooks.ts:569` calls `JSON.parse(m.data)` with no
  try/catch.
- **Fetch races.** `Dns.tsx:85-131` keeps zones and records in local state
  with no cancellation, so a fast zone switch can show the previous zone's
  records. `components/files/FileViewer.tsx:91-129` has the same race on
  `path`. Fix: convert
  to `useQuery` with keys `["dns", node, "records", zone]` and
  `["file", server, root, path]`.
- **Overlapping polls.** `useNodeMetrics` (`hooks.ts:1131-1166`, interval at
  `:1159`) uses a hand-rolled `setInterval`; ticks can overlap.
  `LiveLogs.tsx` is gone. `FabricForm.tsx:110-126` fetches in a mount
  effect. Fix: use query options
  (`refetchInterval`).
- **Lost edits.** `ProfileEditor.tsx:80`:
  `useEffect(() => setP(saved), [saved])` overwrites unsaved edits on any
  refetch. Fix: key the editor on the saved identity, or only reset when not
  dirty.
- **Derived state through effects.** `Files.tsx:119`
  (`useEffect(() => setDraft(path), [path])`), `Files.tsx:120-123`. The
  `Members.tsx` and `LiveLogs.tsx` cases are gone. Fix: key on the identity
  or compute during render.
- **Stale closure.** `HealthTab.tsx:197-229` reads `base`, `dirty`, `mode`
  and `editing` under two suppressed dependency arrays (`:210,228`). A
  reducer fits this state.
- **No-op effect.** Gone: `AppEditor.tsx` no longer exists.

### Done when

Each listed site is fixed and has a test where the logic is testable (the
socket reconnect and the DNS switch are).

---

## U8. Interaction and accessibility

**Severity:** Medium. **Size:** small. **Confidence:** listed sites read;
counts are search results.

- **Native `confirm()`:** `Alerts.tsx:330`, `Files.tsx:274` (a permanent bulk
  delete), `FileViewer.tsx:323`. Use the shared `Confirm` dialog.
  `Dns.tsx:639` defines a private `TypedConfirm`; move it to `ui.tsx`.
- **Mouse-only rows:** `<tr onClick>` with no `tabIndex` or key handler at
  `Alerts.tsx:117`, `Approvals.tsx:132`, `Jobs.tsx:70`, `NodeTable.tsx:239`,
  and in `components/alerts/{SilencesTab,DeliveriesTab,PoliciesTab}.tsx` and
  `components/deploy/ReleasesTab.tsx`.
  Make the row's primary cell a link or a button.
- **Button type:** `Button` and `IconButton` in `ui.tsx` do not default
  `type="button"` (`ui.tsx:83,102`; `CopyIcon` and `Switch` do). Default it.
  253 raw `<button>` elements exist against 503 `<Button>` uses.
- **Index keys on editable lists:** `Dns.tsx:508,600`, `NewContainer.tsx:61`,
  `TargetEditor.tsx:201`, `CheckCard.tsx:199,248` (the `AppEditor.tsx` cases
  are gone). Use a stable id, as `health/model.ts:28` (`newKey`) already does
  (the `StoreDialogs.tsx` example is gone). The other
  `key={i}` uses are static lists and fine.
- **Error boundaries:** `RouteError` (`app/RouteError.tsx:7`, set as the
  default error component at `router.tsx:497`) is the only one. A
  throw in one tab of `NodeDetail` or `ServiceDetail` (`ApplicationDetail`
  is gone), or in
  `TerminalDock`, `JobsDrawer` or `CommandPalette` (rendered outside
  `<Outlet>` in `Layout.tsx:83,114-115`), takes down the route or the shell. Add a small
  reusable `Boundary` around each tab panel and around the shell-level drawers
  and dock.

---

## U9. Duplicated UI helpers and preferences

**Severity:** Medium. **Size:** small. **Confidence:** read.

- **Bytes, three implementations with different unit labels:** `ui.tsx:58`
  (`KiB`), `ProcessPanel.tsx:93` (a local `bytes` that shadows the shared
  name), `charts/TimeSeries.tsx:190` (`fmtBytes`). Rate formatters:
  `Traffic.tsx:48` (`bytesRate`) and `TimeSeries.tsx:200` (`fmtRate`).
- **Uptime, twice:** `node/NodeOverview.tsx:27` and `ProcessPanel.tsx:111`.
- **Error text:** `errorText` exists in `app/toast.tsx:74`, but about 16
  sites re-inline `e instanceof Error ? e.message : String(e)`, including
  `hooks.ts:1272,1314,1350`, `webauthn.ts:49,188`, `ui.tsx:427`,
  `approvals.ts:112,161`, `connectors.ts:141,168,233`.
- **Dates:** raw `toLocaleString()` at `Alerts.tsx:230,235,272` instead of
  `time()` and `ago()`.
- **Progress bars:** the same bar markup is re-implemented in 8 files
  (`NodeTable.tsx:27`, `NodeOverview.tsx:45,269`, `ProcessPanel.tsx:125`,
  `ingress/Certificates.tsx:48`, `ingress/Health.tsx:69`,
  `UploadDialog.tsx:330`, `Clusters.tsx:257`, `AgentUpdates.tsx:514`). The
  `ObjectExplorer.tsx` and `Storage.tsx` copies are gone.
- **Preferences:** `usePrefs` (`src/app/prefs.tsx:78`) only knows theme,
  namespace and sidebar. Eight files re-implement a try/catch `localStorage`
  read and write: `AppStore.tsx:52-60`, `Ingress.tsx:25-32`,
  `NewStack.tsx:59,104`, `ProcessPanel.tsx:239-259`, `FleetNav.tsx:15-24`,
  `Notifications.tsx:37-46`, `CommandPalette.tsx:48,237`,
  `terminal/LoginPicker.tsx:27-37`.

**Fix:** move the formatters to `src/lib/format.ts` (one byte formatter, one
unit convention), move `errorText` to `src/lib/`, add a `Meter` component to
`ui.tsx`, and export a generic `usePref<T>(key, fallback)` from `prefs.tsx`.

**Done when:** each helper has one definition and the same value renders with
the same unit everywhere.

---

## U10. Low-impact UI items

- **Type escapes in `Alerts.tsx`:** seven `as never` casts
  (`:119,120,124,210-212,316`) work around `Badge`'s tone type. Type
  `SEV_TONE` (now in `components/alerts/parts`) and `STATE_TONE` (`:28`) as
  `Record<Severity, Tone>` and export `Tone` from `ui.tsx`. The `Nodes.tsx`
  `search as never` is gone; the fake `ChangeEvent` at `SearchSelect.tsx:87`
  remains.
- **The one `any`:** fixed. `AppEditor.tsx` is gone, and the compose codec now
  lives in `components/service-editor/yaml.ts`; no real `any` remains.
- **Bundle:** fixed. `RUNTIMES` now lives in
  `components/service-editor/sections.ts`, which does not import `js-yaml`;
  only `service-editor/yaml.ts` does.
- **Dependencies:** `@radix-ui/react-tooltip` is now used (`ui.tsx:1`).
  `@types/js-yaml` is still in `dependencies` (`package.json:21`) and belongs
  in `devDependencies`.
- **Layering:** `components/PackageList.tsx:8` imports `categoryIcon` from
  `pages/AppStore`. `components/` has 50 root files beside feature folders;
  `SettingsSections.tsx` and `AgentUpdates.tsx` would sit better in feature
  folders (`AppEditor.tsx` is gone).
- **`ui.tsx`:** about 42 exported components plus formatters in 1,056 lines.
  Split into `ui/` with a re-export when next touched.
- **Styling:** a hard-coded colour at `TerminalPane.tsx:456`
  (`terminal/themes.ts` is a legitimate exception; the `Sidebar.tsx` colours
  are gone). `text-[11px]` 559 times and `text-[13px]` 297 times, plus
  half-pixel one-offs; define `--text-2xs` and `--text-sm-dense` in
  `styles.css`. `Layout.tsx:65` hard-codes `md:ml-[56px]` and
  `md:ml-[216px]` while `Sidebar.tsx:9` defines `SIDEBAR_WIDTH`.
- **`router.tsx`:** fixed. `optStr` and related guards live in
  `src/lib/search` and `router.tsx` uses them (`:4`).

---

# What to keep

Do not refactor these away. New code should follow them.

**Rust**

- Compiler-enforced layering: no service, domain or protocol crate depends on
  an adapter.
- `JobHandler` + `JobRegistry` (`src/forge/crates/services/forge-jobs/src/handler.rs`): the
  engine has no `match` on kind.
- `Caller` as the single authorize-and-audit helper, with denials audited
  inside `authorize` (`src/forge/crates/apps/forge-server/src/auth.rs:97-120`).
- `Idempotency-Key` as middleware (`api/mod.rs:440`), not per handler.
- One `ApiError` and one `IntoResponse`, with internal errors masked.
- Typed ids (UUID v7, one macro in `ids.rs`) and the injected `Clock` with
  `ManualClock`.
- `Action::ALL` checked against the Cedar schema
  (`src/forge/crates/services/forge-authz/src/engine.rs:185`).
- `forge-catalog` sharing one validation between the control plane and the
  helper.
- `forge-files` as the model service: ports in, in-memory fakes in tests.
- `forge-store`: one row mapper per entity, shared decoding helpers in
  `row.rs`, transactions inside the adapter.
- Server background loops tracked and joined on shutdown
  (`src/forge/crates/apps/forge-server/src/lib.rs:138-213`).
- `spawn_blocking` for CPU-heavy work.
- No TODO, FIXME or commented-out code; doc comments that explain why.

**UI**

- Strict TypeScript with `noUncheckedIndexedAccess`, `noUnusedLocals` and
  `noUnusedParameters`.
- One small API client with CSRF and step-up retry in one place, and no tokens
  in browser storage.
- Defensive hooks: `get<unknown>` + normalizer + `.catch` default.
- Conditional `refetchInterval` with WebSocket invalidation as the primary
  path.
- `useAction` for mutation plus invalidation.
- Route-level code splitting, lazy xterm and CodeMirror, typed search params.
- Token-only theming and the shared `ui.tsx` components.
- Radix for every dialog, menu and popover.

---

# Status

Update this table in the pull request that finishes an item.

| ID | Item | Severity | Status |
| --- | --- | --- | --- |
| A1 | Business logic in handlers; concrete store exposed | High | Open |
| A2 | Typed `NodeCommand` | High | Partly done: the server builds every node command as a typed `NodeCommand` (same JSON); typed authorization, wait budgets and idempotent re-dispatch are parked (`refactor-parked.md`) |
| A3 | Process-global state | Medium | Open |
| A4 | Stringly-typed model and errors | Medium | In progress: `StepUpRequired` replaces the `mfa_required:` prefix, a typed `SignIn` replaces the `apikey:` prefix; typed `FabricSpec`/`SiteSpec` in the model wait for S13 |
| A5 | Port gaps | Medium | Open |
| A6 | Two grant models | Medium | Open |
| A7 | Settings registry | Medium | Open |
| A8 | Pagination and handler consistency | Medium | Open |
| A9 | PostgreSQL tests in CI | Medium | Open |
| A10 | Smaller structural items | Low | Open |
| R1 | String errors in the agent | High | In progress: forge-agent `Result<_, String>` 367 to 4 and `map_err(to_string)` 115 to 0; the executor is typed; forge-catalog open; new refusal codes on the wire are parked until after the refactor (fabric codes reach the server since #294) |
| R2 | String actions, statuses, OS | High | In progress: stack node status, stack job op and action, deploy slot state and update policy are serde enums with an `Other` fallback; view states are typed with their area in S7 to S9 |
| R3 | Untyped JSON responses and CLI | High | In progress: no serialise-then-patch left outside `alerts.rs`; shared bodies in `forge-api-types` (D-216); the remaining `Json<Value>` handlers are typed in S7 to S12; the CLI side is in track 2 |
| R4 | Swallowed store errors | High | Done (C3) |
| R5 | Oversized functions | Medium | Open |
| R6 | Duplicated helpers | Medium | Done (C3) |
| R7 | Blocking I/O in async | Medium | Open |
| R8 | Lint policy | Medium | Done (the 108 `panic!`-style test workarounds remain; plain `unwrap()` now works in tests) |
| R9 | Test sleeps and helpers | Medium | Open |
| R10 | Audit and error-code constants | Medium | Done (C3) |
| R11 | Idempotency test on a non-existent route | Medium | Done (C3) |
| R12 | Per-row queries | Medium | Open |
| R13 | Low-impact Rust items | Low | Done (C3) |
| U1 | ESLint | High | Done; CI runs `npm run lint` and `npm test` (#307) |
| U2 | UI tests | High | In progress: 77 tests (pure logic, live socket, DNS wire helpers, formats, fabric subnet maths, the New container draft); browser smoke tests open (need a browser runner and a lab) |
| U3 | Data layer | High | Done: every query and mutation is a hook in `src/api/` (passkeys, routing, ingress profile save and apply, traffic, node runtime and the cluster Containers tab were the last); keys come from `src/api/keys.ts` or the area's `…Keys` object, and no component writes a key array; stack mutations on the shared `useAction` (`successOnly`) |
| U4 | Oversized components | High | Done: FileExplorer 567 to 270 lines, `Dns.tsx` 371 to 226, NewContainer 497 to 344 with a `ContainerDraft`, AddNode's Assisted about 300 to 120 lines (step components on its `useForm` object in `components/onboarding/`), RenameNodeDialog without its reset effect, dialogs mount only while open; not checked in a running app (no lab) |
| U5 | Generated types | High | Parked (`refactor-parked.md`); clashing type names renamed |
| U6 | Loading and error states | Medium | In progress: list error notes, Endpoints lookup errors, shared `QueryState` (Plugins, Registries, Clusters, Endpoints, Vault, SFTP access; the other chains render differently and keep their markup); the retry default parked (`refactor-parked.md`) |
| U7 | Hook bugs | Medium | Done |
| U8 | Interaction and accessibility | Medium | Done: keyboard-openable rows, stable row keys, shared `TypedConfirm`, `Button`/`IconButton` default `type="button"` after marking the 54 submit buttons, `Boundary` around tab panels and shell drawers |
| U9 | Duplicated UI helpers | Medium | Done: shared formatters, `errorText`, `usePref` and `Meter` (three bars with different markup stay) |
| U10 | Low-impact UI items | Low | Done: tone type, js-yaml types, categories, sidebar width, `text-2xs`/`text-sm-dense` tokens, `ui/` folder, SettingsSections and AgentUpdates in feature folders, typed SearchSelect `onChange`; the agent file's text sizes parked |

## Container platform (feat/container-platform), left for later

Found by the branch's quality review. These are not bugs, just debt to pay down when the code is next touched:

- **Untyped Swarm states:** `SwarmStatus.state`, `SwarmTask.state` and `desired_state`, and the service `update_state` are strings. Make them serde enums with an `Unknown` fallback.
- **Untyped Docker JSON in the agent:** `src/forge/crates/apps/forge-agent/src/{swarm,docker_ops}.rs` build their views from untyped Docker JSON (`v["X"].as_str().unwrap_or_default()`). Read typed `#[serde(default)]` structs instead, and give the agent its own Docker error enum.
- **Long functions:** split `deploy.rs` (`start`, `prepare`), `api/docker_resources.rs` (`op`), `forge_catalog::swarm_service::engine_spec` and `api/hooks.rs` (`fire`) into named steps.
- **Handlers calling handlers:** webhooks call the deploy handlers (`services::deploy`, `stacks::deploy`). Move the deploy use cases into services that both can call.
- **Repeated helpers:** `ws_ref`, `server_ref` and `cluster_ref` are repeated. Add `EntityRef::workspace/server/cluster` in `forge-core`.
- **N+1 queries in the swarm view:** add `ServerRepository::get_servers` and `FileRepository::list_roots_for` batch reads for `SwarmService::view` and `privileged_binds`.
- **Live-node cache:** give it single-flight, and cache `service_get` status for 5 seconds.
- **Unbounded lists:** add clamped `limit` parameters to the registry and webhook lists.

- **CODE-02, no compare-and-set on `put_service`:** `ServiceRepository::put_service` overwrites the whole row. Two writers (a webhook tag change and a console edit, or the webhook's compensating restore after a failed deploy) can lose each other's change. Add a version or `updated_at` precondition (`UPDATE … WHERE id = $1 AND updated_at = $2`) and return a conflict when it does not match.

## Developer machines, left for later

- **The docs build fails locally on CPUs without AVX2 (2026-12-06).**
  `npm run build` in `docs/` stops at the search-index step: the prebuilt
  `@pagefind/linux-x64` binary exits with `Illegal instruction` on an Intel
  Xeon E5-2620 v2 (Ivy Bridge, no AVX2). CI's runners have AVX2, so the
  published site and its search are built normally; only a local full build
  on such a machine fails. Options when it matters: build the docs in CI
  only on such machines, or skip the index locally (Pagefind's own
  toolchain built from source would also work).

## fleet-sim findings, left for later (2026-12-05)

Found while getting `fleet-sim` to 1,000 agents on Linux. Not fixed yet:

- **Server CPU grows faster than the fleet: diagnosed 2026-12-06.** With
  1,000 agents, per-second CPU sat near 1 % and spiked to 100 to 340 % for
  3 to 4 s every 25 s. Cause: a push to every node (the names sync, a
  restart) ends all held polls at once, and a fixed 25 s hold kept the fleet
  polling in step; spreading the agents' start did not help, turning the
  names sync off did. The hub now holds each poll for a random 20 to 25 s
  (D-214), and a names pass spreads its sends over the 10 s change gap and
  each node's repair resend over 10 to 12 minutes (#188). Each node is still sent the whole fleet's list while a fleet
  enrolls (O(N²)); the list is serialised once per pass, and signing once per
  list is ruled out, because the signature binds the command to its node.
- **Agent-side spreading, open (needs an agent release).** Two further ways
  to keep a fleet from polling in step, both waiting for an agent release:
  the agent waits a random 0 to 2 s before polling again after an answer that
  carried commands (adds up to 2 s to the next command), and the agent
  spreads its first reconnect after a failure over the hold instead of 0 to
  1 s (helps only after a server restart).
- **Heartbeat cost at scale (diagnosed 2026-12-06, not for now).** At
  1,000 agents the server handles about 44 heartbeats a second (20 to 25 s
  holds) at 40 to 45 % of one core: about 10 to 14 ms of CPU each. A 30 s
  perf profile of a steady stretch, names sync off: SQLite 54 % (it runs on
  sqlx's worker thread, so callers are not attributed), HTTP/2 16 %, TLS
  5 %, the signed server-key announcement 3 %. Per heartbeat the handler
  makes one or two revocation reads, one node-row read, one last-seen write,
  one batched `latest_for` read of the node's seven measurements (5 % on the
  async side) and usually one write transaction of up to 14 statements for
  them (7 %). Counting over 678 heartbeats from 50 agents: `node.load.per_cpu`
  passes its 1 % deadband on 90 % of beats, `node.cpu.percent` on 14 %, and
  every key is rewritten for freshness about every second beat; uptime is
  written only by that refresh. Load per CPU now has an absolute 0.05 band
  (it came after the published benchmark). The other options, for later:
  - stretch the freshness refresh (S): node measurements are fresh for three
    holds and rewritten once less than half is left, so every key is written
    about every second beat; a longer window, or a refresh closer to expiry,
    writes less often. A node's values then go unknown later when it keeps
    heartbeating without measurements (going offline still clears them at
    once);
  - keep each node's latest measurements in memory in the recorder (M): no
    read before each write; assumes this server is the only writer of those
    rows (this replaces the earlier `record_from_agent` item);
  - batch the per-heartbeat writes (M to L): last-seen and measurement rows
    for the whole fleet in one transaction a second instead of about 88; a
    crash loses up to a second of them;
  - cache revocation and node-row lookups in memory (M): two to three reads
    fewer per heartbeat; a revocation must invalidate the cache at once, so
    it needs a security review.
- **The real agent's idle CPU rose (not investigated).** In the 2026-12-06
  benchmark the real `forge-agent` process idled at 0.49 % of one core (three
  runs, 0.46 to 0.54 %), against 0.12 to 0.14 % on 2026-12-05. Still below
  the 1 % target. Recorded only, as performance work stopped.
- **S4 cleared on the idle CPU peak; memory rose (2026-12-07, recorded
  only).** The 1,000-agent idle peak after S4 was 175 % (144 to 182 %,
  three runs), against 123 % in `BENCHMARKS.md`. An A/B on the same machine
  and settings put the commit before S4 (`8ee9839`) at 151 % (141 to
  192 %), so S4 did not change it: the busiest second is noisy, and the
  published 123 % no longer reproduces on this machine. Resident memory did
  move: 215 MB (210 to 220) after S4 against 201 MB (192 to 201) before,
  every run above every earlier one. Not investigated, as performance work
  stopped.
- **Simulated agents fight over the node's fixed log ports.** Every agent in
  the `fleet-sim` process tries to open the node log receivers (5514 and 12201,
  UDP and TCP) and the log listener (5341). Only the first can bind, so a
  500-agent run logs about 500 "address already in use" warnings per port.
  Give simulated agents no fixed ports, as #177 did for the process list.

## Product follow-ups, after the refactor

These are features, not refactor debt. They wait until the refactor is
finished (decided by the maintainer, 2026-12-08, D-215).

- **Show elevated keys when MFA is turned on.** Turning `require_mfa` on
  leaves existing elevated API keys and service-account tokens working
  without a second factor, including ones made while MFA was off. When an
  administrator turns MFA on, show them the elevated keys and tokens that
  exist, and audit that they were shown.
- **Recent step-up for every MFA-guarded action.** An MFA-verified session
  (an authenticator code or a passkey at sign-in or step-up) passes
  MFA-guarded actions for its whole lifetime; only node revoke and remove ask
  an authenticator-app user for a fresh code. Require a recent step-up for
  all MFA-guarded actions, for passkeys and authenticator apps alike.
