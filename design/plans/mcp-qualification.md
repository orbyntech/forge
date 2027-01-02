# MCP qualification evidence (MCP-07)

> Labels MCP-01 to MCP-08, AC-… and E2E-… come from the original MCP
> plans. [`mcp-plan.md`](mcp-plan.md) maps them onto the six steps of this
> branch: MCP-01 is step 1, MCP-02 step 2, MCP-04 step 3, MCP-03 and MCP-06
> step 4, MCP-05 step 5, MCP-07 and MCP-08 step 6.

Branch: `feat/mcp`. This file records what has been exercised, how,
and what has not. A row that was not run is not a pass. Update it with
the exact commit, versions and commands each time evidence is collected.
Never put account names, tokens, hostnames or personal identifiers here.

**Status:** the automated suites pass locally on Linux (section 3). No live
AI app has been connected yet: every row of section 1 is still open.

## 1. Provider compatibility matrix

Status values: `PASS`, `FAIL`, `BLOCKED_VENDOR_ACCESS`, `BLOCKED_NETWORK`,
`NOT_RUN`.

| Client | Priority | Path | Status | Date | Client version | Account tier / policy | Protocol / transport | Evidence (approval, job, audit IDs) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Claude web and desktop (custom connector) | P0 | Remote HTTPS from Anthropic | NOT_RUN | | | | | |
| Claude Code | P0 | Local HTTP | NOT_RUN | | | | | |
| ChatGPT web (developer mode connector) | P0 | Remote HTTPS from OpenAI; eligible workspace | NOT_RUN | | | | | |
| Gemini CLI | P0 | Local HTTP | NOT_RUN | | | | | |
| Gemini custom connected app | P0 conditional | Vendor cloud | NOT_RUN (no custom MCP in the consumer app found when writing; verify) | | | | | |
| Codex CLI | P1 | Local HTTP | NOT_RUN | | | | | |
| Cursor | P1 | Local HTTP | NOT_RUN | | | | | |
| VS Code / Copilot | P1 | Local HTTP | NOT_RUN | | | | | |
| Reference client (official SDK or Inspector) | P0 | Local HTTP | NOT_RUN | | | | | |

What each live run must show: URL registration or CIMD sign-in, consent
with the chosen mode and scope, tools listed, one read, one Ask change
approved in the console with its job ID, refresh, and revoke followed by a
`401`. Needs: a temporary lab Forge on a trusted `https` name with no route
to real infrastructure, eligible vendor accounts, and maintainer
authorisation for the exposure. Tear the lab down and revoke every
connector afterwards.

**Release claim until P0 rows pass:** "MCP endpoint for the legacy
(`initialize`) and 2026-07-28 protocol revisions, tested with Forge's own
protocol tests". No claim of compatibility with a named client.

## 2. End-to-end and security suites

Automated tests are in `src/forge/crates/apps/forge-server/tests/it/mcp.rs`
and `mcp_lifecycle.rs` next to it (server), and `src/forge/crates/adapters/forge-store/tests/it/approvals.rs`
(store), plus unit tests in `forge-server/src/api/mcp/tests.rs`, `api/mcp_status.rs` and the
`forge-agents` crate (`facts.rs`, `redact.rs`, `scope.rs`, `operation_key.rs`, `target.rs`).

| ID | Covered by | Gaps |
| --- | --- | --- |
| E2E-01 | `discovery_registration_and_consent_bind_tokens_to_mcp`, `revoking_a_connection_or_client_cancels_its_approvals_and_refusals_are_audited`, `scoped_connections_reach_only_their_projects_and_environments` | Consent UI not exercised in a browser |
| E2E-02 | `read_only_refuses_every_change_tool_and_queues_nothing` | — |
| E2E-03 | `ask_mode_waits_for_the_owner_who_runs_it_in_the_console`, `expired_requests_do_not_block_new_ones` | Restart runs against a simulated node (`a_restart_in_a_protected_environment_waits_and_then_runs_once`); a real node is a lab run |
| E2E-04 | `auto_mode_runs_changes_directly_only_outside_protected_environments`, `auto_mode_runs_changes_through_the_rest_handlers_and_never_mfa`, `lifecycle_tools_are_off_by_default_and_rollouts_always_wait_for_a_person`, `an_approved_rollback_names_what_it_changes_and_runs`, `an_agent_restarts_a_service_directly_and_hears_when_it_fails` | — |
| E2E-05 | `approving_rechecks_that_connectors_are_on_and_the_mode_still_allows_it`, `approving_refuses_a_target_that_left_the_scope_or_became_protected`, `approving_after_the_owner_lost_access_runs_nothing`, revocation test above | — |
| E2E-06 | Scope test, `a_limited_connection_sees_only_its_environments_of_a_project`, `agents_of_people_with_disjoint_access_reach_only_their_own`; Cedar in every handler (existing `api_authz` suite) | — |
| E2E-07 | `a_refresh_token_is_spent_once_even_by_concurrent_requests`, `metadata_documents_on_internal_addresses_are_never_fetched`, `malformed_or_mismatched_requests_never_dispatch`, MCP-02 OAuth tests, `forwarded_headers_never_change_the_issuer_or_the_resource` | — |
| E2E-08 | `whole_node_file_contents_never_reach_an_agent`, `sensitive_reads_are_audited_without_their_contents`, redaction unit tests | Prompt injection through real log content (lab) |
| E2E-09 | `concurrent_requests_never_pass_the_pending_approval_cap`, `an_operation_key_names_one_change_however_often_it_is_asked`, `a_run_forge_never_finished_is_unknown_and_never_runs_again`, `a_direct_auto_change_is_recorded_and_its_key_never_runs_it_twice`, store races on SQLite and PostgreSQL | Crash between claim and dispatch simulated by state, not fault injection |
| E2E-10 | `oversized_requests_are_refused_before_they_are_read`, limiter unit tests | No load or saturation measurement |
| E2E-11 | — | Offline node, store failure, partial job failure: lab |
| E2E-12 | `connections_and_approvals_survive_the_upgrade_unchanged` (SQLite), PostgreSQL migration test | Restore drill not run |
| E2E-13 | Whole workspace test suite in CI | — |
| E2E-14 | `connector_endpoints_need_a_pinned_address`, `the_console_reads_the_mcp_setup_and_pending_counts` | Live LAN/VPN and public TLS runs |

## 3. Commands

| Command | Where | Status |
| --- | --- | --- |
| `cargo fmt --all -- --check` | local | PASS |
| `python3 ../../scripts/dev/style_check.py --check` | local | PASS (0 missing) |
| `cargo clippy --workspace --all-targets -- -D warnings` | local | PASS |
| `cargo nextest run --workspace` | local | PASS |
| `cargo test -p forge-store --features postgres` with `FORGE_TEST_POSTGRES_URL` | local, `postgres:16`; also CI job "Store on PostgreSQL" | PASS |
| `cargo deny check`, `cargo audit` | local | PASS; no dependency added |
| `npm run build` (console) | local | PASS |
| `npm run build` (docs) | local | PASS |
| `npm run lint`, `npm test` (console) | local | PASS |
| `claude plugin validate ./scripts/packaging/claude-plugin` | local | PASS, with a warning: no privacy policy address |
| Windows CI | CI | NOT_RUN |

## 4. Performance

No baseline exists. Measure on the lab with MCP off, on and idle, bounded
load, sustained load and saturation: CPU, memory, p50/p99 latency, in-flight
calls, refusals. Agree numeric thresholds with a maintainer before release.
Configured bounds (not measured): 60 calls/min, burst 20, 4 in flight per
connection, 256 in flight in total, 10,000 tracked connections, 10 pending
approvals per connection, 1 MiB requests, 64 KiB results.

## 5. Open items before release

1. CI green on the pull request, both store engines.
2. P0 provider rows run, or the release claim above approved by a maintainer.
3. Threat model signed off (`mcp-threat-model.md`, section 6).
4. Lab runs for E2E-03, E2E-08, E2E-11, E2E-14 and the restore drill.
5. Performance baseline.
