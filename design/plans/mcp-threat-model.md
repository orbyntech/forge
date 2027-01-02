# Threat model: AI connectors (MCP)

> Labels MCP-01 to MCP-08, AC-… and E2E-… come from the original MCP
> plans. [`mcp-plan.md`](mcp-plan.md) maps them onto the six steps of this
> branch: MCP-01 is step 1, MCP-02 step 2, MCP-04 step 3, MCP-03 and MCP-06
> step 4, MCP-05 step 5, MCP-07 and MCP-08 step 6.

Scope: the MCP endpoint (`/mcp`), connector OAuth (registration, consent,
tokens), approvals, and the paths an agent's request takes through
`/api/v1`. Decisions referenced: D-073, D-364 to D-368. This document gates
MCP-04: **no new write or destructive MCP tool is enabled until a security
reviewer signs it off (section 6).**

## 1. Assets

| Asset | Why it matters |
| --- | --- |
| Fleet changes (deploy, refresh, service actions, job cancel) | Outages, especially in protected (production) environments |
| Node content (files, logs) and the audit log | Data an agent can collect and send to its provider |
| Secrets in results (passwords, tokens, DSNs, registry URLs) | Reuse outside Forge |
| Connector tokens and grants | Standing access on a person's behalf |
| The approver's console session | Approval runs as that person |
| Server capacity (memory, DB, in-flight work) | Availability for people and agents |

## 2. Trust boundaries

1. **Agent provider ↔ Forge** (`/mcp`, bearer token). Everything the agent
   sends is untrusted, including tool arguments, `operation_key` and client
   metadata.
2. **Forge ↔ the person** (console session, CSRF, MFA). Only this side
   approves, denies, connects or chooses scope.
3. **MCP layer ↔ REST handlers.** Tools dispatch through the in-process
   router; Cedar authorizes in the handler as the connection's user.
   The MCP layer only narrows (mode, scope, protected guard, projection).
4. **Results ↔ agent.** Everything returned passes `agent_view`
   (decode, allowlist, redact).

## 3. Threats and controls

| # | Threat | Controls | Tests | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | **Malicious connector** asks for changes beyond what the person meant | Mode per connection, capped by `[mcp] max_mode`; Ask by default; read-only refuses changes; destructive tools always need approval; scope (D-365) limits tools and environments | `auto_mode_runs_changes_directly_only_outside_protected_environments`, `scoped_connections_reach_only_their_projects_and_environments`, decision-matrix unit tests in `api/mcp/tests.rs` | Within its mode and scope, a connector acts with the person's full Cedar rights |
| T2 | **Compromised client token** | Tokens stored hashed; short-lived access tokens; revoking a connection or client ends tokens and cancels pending approvals; approvals need the person's web session with CSRF, never a connector token | OAuth/refresh tests (MCP-02), approval tests (`connector tokens cannot decide`) | A stolen token acts until revoked, within mode and scope |
| T3 | **Prompt injection** via file, log or app content the agent reads | Tool results are data; changes from untrusted content still pass mode, protected guard and approval; approval page shows arguments as data, escaped | Console escaping (MCP-05 AC-05.3 pending) | An injected agent in Auto mode can still change unprotected environments in scope. Mitigation is Ask mode or a narrow scope |
| T4 | **Privileged but over-scoped human session**: an admin connects an agent and the agent inherits admin rights | Scope picker on consent; `max_mode`; protected environments never run directly; approval re-checks mode, scope and target at approve time (D-364, D-365) | scope tests; approve-time checks in `still_permitted` | Unscoped connections keep the person's full rights; that is the documented default |
| T5 | **Cross-tenant / cross-resource access** | Cedar in every REST handler; before a change is resolved or queued, the target's own read route is called with the agent's token, so a target the person cannot see is refused without revealing its environment; scope IDs must belong to the person's workspace (`check_scope`); targets resolved from Forge's records, never from arguments; scoped list results cut to the scope | scope validation test; `scoped_connections_reach_only_their_projects_and_environments` | The pre-check is read access; the change's own permission is checked by its handler when it runs |
| T6 | **Registration abuse** (DCR floods, hostile metadata) | `registrations_per_hour`; global and per-user pending-consent caps (1000 / 10); CIMD fetch blocks local addresses unless `metadata_allow_local`; document reads limited per person (10/min, 2 at once) and in total (16 at once), after the PKCE and hourly-cap checks; new and changed clients audited | MCP-02 tests, `registered_and_metadata_clients_are_counted_apart`, limiter unit tests | Rate limits are per process, not distributed |
| T7 | **Approval floods** and **load from one agent** | At most 10 pending per connection, checked and inserted in one transaction; 15-minute expiry; per-connection rate (60/min, burst 20) and 4 in flight; global 256 in flight; bounded bucket table (10,000). The slot is taken before any lookup, record or audit write and held until the call is done; limit refusals are logged, not audited; a revoked connection cannot insert approvals | `concurrent_requests_never_pass_the_pending_approval_cap` | PostgreSQL path tested in CI's PostgreSQL job once it runs |
| T8 | **Stale state**: target moves to production, mode lowered, scope shrunk after queuing | Approve re-reads connection, client, mode, scope and the target's environment; any change → `409`, nothing runs | Mode/revocation tests; `approving_refuses_a_target_that_left_the_scope_or_became_protected` (records changed directly: no API moves a stack) | See section 5 |
| T9 | **Revocation races**: approve while the connection is revoked | Revocation cancels pending rows with a guarded update; approve claims with a guarded `pending → approved` update; only one wins | cancel/approve tests | Narrow window where approve passed `still_permitted` just before revocation; the claim still wins once |
| T10 | **Restart / crash mid-run**, and retries running a change twice | Claim before run; sweep marks claims older than 10 minutes `unknown`, never replayed; operation keys deduplicate queued **and** direct runs (D-366, D-368) | `a_run_forge_never_finished_is_unknown_and_never_runs_again`, `a_direct_auto_change_is_recorded_and_its_key_never_runs_it_twice`, `an_operation_key_names_one_change_however_often_it_is_asked` | A change Forge started but never recorded must be checked by a person |
| T11 | **Secret leakage** in results, errors, approvals, audit | Per-tool field allowlists; name-based redaction; URL password masking in values and errors; pattern search in error text, log messages and command output; approved results stored redacted; sensitive reads audited without contents; request logs record paths only | `redact.rs` unit tests, `sensitive_reads_are_audited_without_their_contents` | Secrets in file contents, in unusual free text or under ordinary names are not found (D-367) |
| T13 | **Agent-driven rollouts** (MCP-06): an agent deploys or rolls back a release, or stops a service | Off unless `[mcp] lifecycle_tools`; rollouts and rollbacks always need approval with MFA; explicit release number bound in the approval; the approval names the service, environment, release and serving release from Forge's records; a failed action is recorded as failed; instance actions limited to start, stop and restart; no manifest, spec, env or mount arguments; results keep only the deployment record; Forge's release gates still apply | `lifecycle_tools_are_off_by_default_and_rollouts_always_wait_for_a_person`, `tests/it/mcp_lifecycle.rs` (a service on a simulated node), unit tests in `api/mcp/tests.rs` | Auto mode can stop an instance in an unprotected environment |
| T12 | **Whole-node content** reaching an agent | `forge_read_file`/`search_files` with a whole-node root always need approval; field allowlists | `call_decision` unit tests | A person who approves it lets the content through |

## 4. Audit coverage

Recorded with actor, connection and client, never credentials: connection
grants and revocations (with scope), tool denials, approval requests,
decisions (including refused decisions), the handler's own entry for the
executed change (with the approval ID), and `mcp.tool.read`. An audit write
failure is logged and the call continues; MCP audit does not block a call.
That matches the existing outage policy for console actions.

## 5. Known gaps (accepted for review, not hidden)

- Migrations 0036 and 0037 only add nullable columns and an index; an
  older server ignores them (upgrade tested on SQLite in
  `connections_and_approvals_survive_the_upgrade_unchanged`).
- Bounded-state stress (AC-04.5) has unit-level bounds but no recorded
  stress baseline.
- Limits are per process; several Forge processes multiply them.
- **Protection race in auto mode:** the target is re-read after the change
  is recorded and immediately before dispatch, so protection switched on,
  a move or a scope change before that point stops the call. Protection
  switched on during the dispatch itself is not seen: the REST handlers do
  not re-check agent rules. Closing it fully needs the job-acceptance path
  to carry the agent's expectation; not done. No concurrent test exists.
- `forge_deploy_stack` without `revision` deploys the latest revision when
  approved, which may differ from the latest when it was asked; bind an
  explicit revision in the approval (follow-up).
- Expired-approval sweeps run inside ordinary requests; moving them to a
  background task is a follow-up.
- Secrets in compose YAML or free-text files are not reliably redacted
  (D-367); safe projections exist only for the tools listed in
  `api/mcp/project.rs`.

## 6. Sign-off

An automated static review of the branch found no critical or high issue,
three medium and seven low ones; all ten are fixed on the branch. It is
input for the reviewers below, not a sign-off.

| Role | Name | Date | Result |
| --- | --- | --- | --- |
| Security reviewer | | | |
| Maintainer | | | |

New write or destructive MCP tools stay disabled until this table is
filled in with an approval.
