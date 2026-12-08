# Refactor: parked items

Work the refactor did not do because it would weaken a security check, change
the REST API, the wire format or the database schema, risk data loss, or
could not meet its step's "Done when". Each entry says what was parked and
what is needed from the maintainer. Tracks append their own sections:
track 1 (server), track 2 (agent, CLI, catalog), track 3 (console).


## Track 3: run the console's lint (and later its tests) in CI and the root command lists

U1 added `npm run lint` in `src/console` (D-280). Track 3 changes only
`src/console` and `docs/`, so these one-line edits are the maintainer's:

- `.github/workflows/ci.yml`, job `web`, step **UI**: run
  `npm ci && npm run lint && npm run build` (U1's "Done when" asks for lint in
  CI). When U2 lands, add `npm test` the same way.
- The command lists in the root `CLAUDE.md` (**Commands**), `CONTRIBUTING.md`
  (step 5) and `src/console/CLAUDE.md`: add `npm run lint` (and `npm test`
  after U2) beside `npm run build`. The docs contributing page already lists
  them.
## Track 1: A2 points 4 to 6, typed authorization of node commands

- **What is parked.** The A2 fix in `code-quality.md` also asks for `required_action()`, `wait_budget()` and `is_idempotent()` on the typed `NodeCommand`, and for re-dispatching after a restart only when a command is idempotent.
- **Why.** `POST /servers/{id}/commands` stores the command exactly as the caller sent it. Reading it through the typed enum changes results for malformed commands:
  - some would need a stronger Cedar action (`server.command` instead of `server.manage` or `proxy.manage`), so the API answers 403 where it now accepts and fails the job;
  - some refusal texts would change;
  - `{"type":"ping","action":"apply"}` would wait 2 minutes instead of 20.
  
  Limiting re-dispatch to idempotent commands changes what happens after a control-plane restart. `tests.rs` in `jobs/agent_command/` pins today's results for these cases.
- **Done instead.** The server builds every command as a `NodeCommand` that serialises to the same JSON. Authorization, parsing and the wait still read the raw JSON.
- **Needed from you.** Should malformed commands be refused up front (a stricter API), and should re-dispatch be limited to idempotent commands? With a yes to either, it becomes a `fix/` pull request with a `DECISIONS.md` entry.


## Track 2: security, report privately: an app-account check in the agent helper

- **What is parked.** A reviewer of the R1 apps PR (#279) noted a check in `forge-agent`'s `apps/account.rs` (`shaped_like_app_account`) that may not fail closed when a system lookup fails. It is outside the refactor's scope (no behaviour change allowed) and is not filed as a public issue.
- **Needed from you.** Assess it privately (see `SECURITY.md`); if confirmed, fix it in a `fix/` pull request with a test.

## Track 3: generated console types from the OpenAPI document (U5)

U5 asks for console types generated from the server's OpenAPI document and
a CI check that fails when a response type changes without the console
changing. The document exists only at run time (`GET /api/openapi.json`,
built from the route scan and `JsonSchema` types), so the console's CI has
nothing to generate from without building and starting the server. Needed
from the maintainer, server side:

- A way to emit the document without a running server, for example a
  `forge-server` test or subcommand that writes it to a checked-in file
  (say `docs/openapi.json`) and fails when the file is stale.
- Then track 3 can add `openapi-typescript` (MIT, dev only), generate
  `src/console/src/api/schema.d.ts` from that file, alias the
  `api/types.ts` types to it and fail the build on drift.

Coverage limits what this buys: a recent server's document typed 231
schemas over 345 paths; endpoints that return `Json<Value>` (R3) have no
schema to generate from. The console-only part of U5 (the clashing type
names) is done in its own PR.
## Track 1: R1 step 2, typed refusal codes on the agent link

- **What is parked.** Code-quality R1 step 2 adds error codes to `forge_proto::RefusalCode` so the server can tell agent refusals apart without reading their text.
- **Why.** New codes change the agent wire format: an older server or agent would not know them.
- **Decided.** Stays parked until the refactor is finished (maintainer, 2026-12-08). Issue #294 (fabric refusal codes never reach the control plane) belongs with it and stays open.
