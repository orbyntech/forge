---
title: Testing
description: What the test suites prove and how the acceptance criteria map to tests.
sidebar:
  order: 2
---

`cargo test --workspace` (in `src/forge`) runs more than 2,000 tests. Integration tests use real
components: SQLite, Cedar, TLS, the agent library, the plugin runner binary and
the server binary. Nothing security-relevant is mocked.

On a machine with many cores, [`cargo nextest`](https://nexte.st) runs the same
tests faster, because each gets its own process and they do not share limits
such as the one on password hashing. It does not run doc tests:

```sh
cargo install cargo-nextest --locked
cargo nextest run --workspace
```

## Acceptance criteria → tests

| Criterion | Test |
| --- | --- |
| Unauthorized actions denied at the **API** | `forge-server/tests/it/api_authz.rs` — `roles_are_enforced_at_the_api`, `cookie_sessions_require_csrf_for_mutations`, `org_admin_cannot_escalate`, `revoking_a_role_takes_effect_immediately` |
| … at the **job runner** | `forge-jobs/tests/engine.rs` — `runner_denies_when_role_revoked_after_submission`, `unauthorized_submission_is_denied`; `agent_link.rs` — `unauthorized_users_cannot_command_servers` |
| … at the **agent** | `forge-server/tests/it/agent_link.rs` — `agent_local_policy_denies_unlisted_commands`; `forge-proto` signing tests (bad signature, wrong target, expiry, replay, restart boundary) |
| Kill mid-job → resume | `forge-server/tests/it/resume.rs` — real binary, hard kill, restart; `forge-jobs` — `crashed_worker_job_resumes_from_last_incomplete_step` |
| Tampered audit entry detected | `forge-audit/tests/chain.rs` (modify, delete, re-hash forgery); `api_authz.rs` — `tampered_audit_entry_is_detected_via_api` |
| Plugin over budget stopped and quarantined | `forge-plugin-runner/tests/lifecycle.rs` — fuel, wall clock, memory |
| Plugin permissions = user ∩ plugin ∩ policy | `lifecycle.rs` — `effective_permission_is_user_intersect_plugin`, `plugin_sees_only_what_the_user_can_see` |
| Version/capabilities | `api_authz.rs` — `version_and_capabilities_are_public` |
| MCP: legacy and 2026-07-28 clients share the tools and checks | `forge-server/tests/it/mcp.rs` — `legacy_and_modern_clients_share_the_endpoint_and_the_tools` |
| MCP: malformed, mismatched or unauthenticated messages never run anything | `mcp.rs` — `malformed_or_mismatched_requests_never_dispatch`, `oversized_requests_are_refused_before_they_are_read`; unit tests in `src/api/mcp/protocol.rs` |
| MCP: whole-node file contents never reach an agent, in any mode or era | `mcp.rs` — `whole_node_file_contents_never_reach_an_agent` |
| MCP OAuth: connectors named by a metadata document sign in; anonymous requests fetch nothing; internal addresses are never fetched | `mcp.rs` — `connectors_named_by_a_metadata_document_sign_in_without_registering`, `metadata_documents_on_internal_addresses_are_never_fetched`; `forge-identity` `connectors.rs` unit tests; `client_metadata.rs` unit tests |
| MCP OAuth: a refresh token is single use under concurrency | `mcp.rs` — `a_refresh_token_is_spent_once_even_by_concurrent_requests` |
| MCP: stable tool catalog, bounded rate-limit table | `src/api/mcp/tests.rs` — `the_catalog_is_unchanged`, `schemas_are_closed_objects_without_header_mirrors`, `the_connection_table_is_bounded_and_never_evicts_a_live_limit` |
| MCP: auto mode runs changes directly only in unprotected environments; unknown targets wait | `mcp.rs` — `auto_mode_runs_changes_directly_only_outside_protected_environments`; `forge-agents` `target.rs` unit tests |
| MCP: concurrent requests never pass the pending-approval cap; the server-wide call bound holds | `mcp.rs` — `concurrent_requests_never_pass_the_pending_approval_cap`; `src/api/mcp/tests.rs` — `the_server_wide_bound_holds_across_connections_and_frees_on_drop` |
| MCP: scoped connections reach only their projects and environments; bad scopes are refused; approving re-checks scope and target | `mcp.rs` — `scoped_connections_reach_only_their_projects_and_environments`, `approving_refuses_a_target_that_left_the_scope_or_became_protected`; `forge-agents` `scope.rs` unit tests |
| MCP: an operation key names one change; a run Forge never finished becomes `unknown` and never runs again; direct auto changes are recorded | `mcp.rs` — `an_operation_key_names_one_change_however_often_it_is_asked`, `a_run_forge_never_finished_is_unknown_and_never_runs_again`, `a_direct_auto_change_is_recorded_and_its_key_never_runs_it_twice`; `forge-agents` `operation_key.rs` unit tests |
| MCP: sensitive reads are audited without contents; results and approval results are redacted | `mcp.rs` — `sensitive_reads_are_audited_without_their_contents`; `forge-agents` `redact.rs` unit tests |
| MCP: each person's agent reaches only what that person may; a person who lost access cannot run a change by approving it | `mcp.rs` — `agents_of_people_with_disjoint_access_reach_only_their_own`, `approving_after_the_owner_lost_access_runs_nothing` |
| MCP: preview read tools and release and service tools are off by default; field allowlists apply; rollouts always wait and bind an explicit release | `mcp.rs` — `preview_read_tools_are_hidden_until_enabled_and_return_allowed_fields`, `lifecycle_tools_are_off_by_default_and_rollouts_always_wait_for_a_person`; `src/api/mcp/tests.rs` — `results_keep_only_allowed_fields`, `rollouts_bind_an_explicit_release_and_instances_take_only_safe_actions`, `a_started_rollout_shows_the_deployment_not_its_plan` |
| MCP: the console reads the setup checks and pending counts | `mcp.rs` — `the_console_reads_the_mcp_setup_and_pending_counts`; `src/api/mcp_status.rs` unit tests; console `src/api/mcp.test.ts` |
| MCP: a read-only connection refuses every change tool and queues nothing | `mcp.rs` — `read_only_refuses_every_change_tool_and_queues_nothing` |
| MCP: Host and forwarded headers never change the issuer, the resource or the challenge | `mcp.rs` — `forwarded_headers_never_change_the_issuer_or_the_resource` |
| MCP store: the pending cap and operation keys hold under races on SQLite and PostgreSQL; connections and approvals survive the upgrade | `forge-store/tests/it/approvals.rs`. The PostgreSQL test runs when `FORGE_TEST_POSTGRES_URL` names a disposable database; CI's **Store on PostgreSQL** job sets it |

## Per crate

| Crate | Focus |
| --- | --- |
| `forge-authz` | role × action matrix, scope isolation, MFA guardrail, strict validation |
| `forge-store` | migrations, leases and fencing, idempotency, single-use tokens, resolver |
| `forge-identity` | RFC 6238 and RFC 7636 vectors, CSRF, PKCE, refresh rotation, OIDC linking |
| `forge-pki` | CSR subject override, CA persistence, token format |
| `forge-secrets` | envelope round trip, AAD binding, tamper detection |

## Writing tests

- Use `tempfile` directories and real SQLite; tests run in parallel.
- Poll for conditions with a deadline; never rely on a fixed sleep.
- Assert on denial *and* on the audit entry it produced where relevant.

## Test layout

Every integration test binary links its whole crate statically. For
`forge-server` that is about 70 MB of code and 140 MB of debug info per binary,
so a crate's integration tests share **one** binary instead of one per file:

| Path | Contents |
| --- | --- |
| `tests/it/main.rs` | Declares each test file as a module, and the shared harness once |
| `tests/it/<area>.rs` | The tests for one area, such as `api_authz.rs` or `files.rs` |
| `tests/common/mod.rs` | `forge-server` only: the in-process server harness, used as `crate::common` |

`forge-server` and `forge-store` use this layout. To add tests, create
`tests/it/<area>.rs` and add `mod <area>;` to `tests/it/main.rs`. Don't add a
new top-level `tests/<area>.rs`: it becomes another binary that links the whole
crate again.

All modules run in one process, in parallel. Keep each test independent:

- Bind `127.0.0.1:0` and read the port back; never use a fixed port.
- Use your own `tempfile` directory; never change the current directory.
- Don't call `std::env::set_var` at runtime. Pass settings through the config
  instead.

Run one area's tests with a module filter:

```sh
cargo test -p forge-server --test it api_authz::
```
