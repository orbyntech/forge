# MCP plan for Claude, ChatGPT and Gemini (on `develop`)

This plan restarts the MCP work on `develop`, after release 0.0.4. It
replaces the earlier `mcp-integration` branch, which could not be merged. That
branch was written on the old single-file `api/mcp.rs` and the old
`config.rs`, before D-208 moved feature logic into service crates. Its code is
used only as a reference while porting.

## Where `develop` stands

- **Endpoint:** `/mcp`, Streamable HTTP and stateless, speaking JSON-RPC 2.0
  through the `initialize` handshake. It supports revisions 2025-06-18,
  2025-03-26 and 2024-11-05.
- **Modes:** read-only, Ask and Auto, capped by `[mcp] max_mode`. Destructive
  and MFA-guarded tools always wait for the person. Approvals are capped at 10
  pending per connection, and each lasts 15 minutes.
- **Tools:** 24, each a thin wrapper over one `/api/v1` route, dispatched in
  process so Cedar, MFA and audit run in the handler.
- **Sign-in:** OAuth with dynamic registration, PKCE, and audience-bound
  tokens.
- **Code layout:**
  - the handlers are in `forge-server/src/api/mcp/*`;
  - connectors are in `forge-identity`;
  - approvals are typed (`ApprovalStatus`);
  - configuration is in `config/settings.rs`;
  - the console has Vitest (D-281);
  - the CLI has `approvals` and `connectors` commands.

## Rules this plan follows

- **Business rules go in a service crate** (CLAUDE.md, D-208). This covers
  the decision matrix, the environment guard, scopes, operation keys, the
  approval lifecycle and redaction. Handlers in `api/mcp/*` parse, authorize,
  call one service method, audit and respond. Wire parsing (the protocol) is
  HTTP-layer code and stays in `api/mcp`.
- **New migrations start at 0036 (develop took everything up to 0035).** New decisions start at the next free
  number in `DECISIONS.md`.
- **One branch, `feat/mcp`, and one PR into `develop`.** Each step is one or
  more commits there, with its tests and docs.

## Steps

| Step | Status | Content | Acceptance |
| --- | --- | --- | --- |
| 1 | Done | The 2026-07-28 stateless protocol next to the legacy handshake. Strict JSON-RPC parsing (one object, no duplicate keys). Header mirrors checked against the body. `server/discover`. Legacy clients prefer 2025-11-25. A body limit on `/mcp` before it is read. A bounded rate-limit table. | Both protocol versions work end to end. Malformed or mismatched requests never dispatch. The tool list is unchanged |
| 2 | Done | Connectors named by a client metadata document (CIMD), fetched only for a signed-in person and never from local addresses. Refresh tokens spent atomically | A refresh token is spent once under concurrency. No fetch to internal addresses |
| 3 | Done (crate `forge-agents`, D-364 to D-368) | New service crate for agent policy: <ul><li>auto mode never changes a protected or unknown environment directly;</li><li>connection scopes (projects and environments);</li><li>an atomic pending cap;</li><li>operation keys;</li><li>an `unknown` status for runs that never finished;</li><li>direct auto runs recorded as approvals;</li><li>approving checks mode, scope and target again;</li><li>redaction and `agent_view`, with sensitive reads audited.</li></ul> Migrations 0036 and 0037 | Protected changes always wait for a person. A key never runs twice. Scope and target changes refuse with `409`. Store races hold on SQLite and PostgreSQL |
| 4 | Done (D-369, D-370) | Preview read tools behind `[mcp] preview_tools`. Release and service tools behind `[mcp] lifecycle_tools`, where rollouts always wait for a person with MFA | Off by default. Field allowlists apply |
| 5 | Done (D-371) | The AI integrations panel and `GET /api/v1/mcp/status`. Scope and waiting counts per connection, and the target and operation key on approvals, with Vitest tests. The CLI shows the new states and still cannot approve | Console tests pass. The CLI never escalates |
| 6 | Done (D-372) | The threat model, a qualification record (provider matrix, E2E map), the operator runbook, distribution readiness, and the README claims | Claims match the evidence. The docs build is green |

Live provider tests (Claude, ChatGPT, Gemini CLI and others) need vendor
accounts and an authorised lab Forge on a trusted `https` name. They are
recorded in step 6, and nothing is published without the owner's approval.

## Not in scope

- An Orbyn-hosted relay, OAuth broker or tenant registry.
- A vendor listing that needs one central Forge address. The Claude plugin takes
  each user's own address; see [`mcp-distribution.md`](mcp-distribution.md).
- SSE streams, resources and prompts.
