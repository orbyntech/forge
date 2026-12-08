# Refactor: parked items

Work the refactor did not do because it would weaken a security check, change
the REST API, the wire format or the database schema, risk data loss, or
could not meet its step's "Done when". Each entry says what was parked and
what is needed from the maintainer. Tracks append their own sections:
track 1 (server), track 2 (agent, CLI, catalog), track 3 (console).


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

## Track 3: U6 retry default

**What:** U6 asks to decide the query `retry` default once in
`src/console/src/main.tsx` (no retry on a 4xx, up to 3 on a network error or a
5xx) instead of the 61 per-query `retry: false`.

**Why parked:** it changes behaviour. Queries that retry three times today on a
4xx would stop retrying, and queries with `retry: false` would start retrying
on a 5xx, so pages show errors at different moments and send different
requests.

**Needed from the maintainer:** a yes or no on that default. With a yes, the
change is one `retry` function in `main.tsx` plus deleting the `retry: false`
lines that then match it.

## Track 1: S7 security, report privately: remote access

The security reviews of S7's moves noted two existing weaknesses in the
remote-access code (port tunnels and SSH endpoints). The moves neither cause
nor change them. Needed from the maintainer: ask track 1 for the details
privately and decide whether to fix them before or after S7.

Three low, pre-existing findings from the S7 review (report privately).

## Track 2: R3 CLI bodies with typed ids

R3 moves each request body the CLI sends into `forge-api-types` (D-216), so
the server and the CLI share one struct. These bodies hold typed UUID ids
(`ServerId`, `WorkspaceId`, `StackId`, ...) that the CLI fills from a string
the user typed. Today the CLI sends that string and the server refuses a bad
one with a 400. They are not moved, and their CLI copies stay as they are:

| Body | Endpoint | Server file | CLI |
| --- | --- | --- | --- |
| `SilenceBody` | `POST /silences` | `api/silences.rs` | `silencecmd/bodies.rs` (own copy) |
| `RuleInput` | `POST /alert-rules` (from a template) | `api/alerts.rs` | `alerttemplates.rs` `rule_body` (also copies `description`, `severity`, `spec` from the template JSON as they are) |
| `NewAssignment` | `POST /access/assignments` | `api/access.rs` | `profilescmd/profiles.rs` (`user_id` from a raw id) |
| `WebhookBody` | `POST /webhooks`, `PUT /webhooks/{id}` | `api/webhooks.rs` | `containercmd/webhooks.rs` (`--stack` into `StackId`) |
| `ObjectInput` | `POST /clusters/{id}/swarm/objects` | `api/swarm_stacks.rs` | `swarmcmd/objects.rs` (`--from-vault` into `vault_item_id`; also holds a forge-catalog type) |
| `AdoptBody` | `POST /services/adopt` | `api/services/adopt.rs` | `rescmd/services.rs` (`resolve_environment` passes id-like text through) |
| `FileInput` | `POST /services/plan`, `/services/apply` | `api/service_files.rs` | `servicefilecmd.rs` (same `environment_id`) |
| `Placement` | `PUT /services/{id}/instances` | `api/services/placement.rs` | `appspec` (pinned test uses `"s1"`, `"s2"` as server ids) |
| `PreviewInput`, `CreateInput`, `FromTemplateInput` | `POST /stacks/preview`, `/stacks`, `/stacks/from-template` | `api/stacks/create.rs` | `rescmd/stacks.rs`, `containercmd/templates.rs` (`environment_id`) |
| `CreateEnvironment`, `MoveEnvironment` | `POST /environments`, `PUT /environments/{id}/cluster` | `api/tenancy.rs` | `admincmd/settings.rs` (`cluster_id()`, `project_id()` pass id-like text through) |
| `CreateBinding` | `POST /role-bindings` | `api/tenancy.rs` | `admincmd/access.rs` (`role` is a typed enum filled from user text) |
| `CreateToken` | `POST /enrollment-tokens` | `api/servers.rs` | `admincmd/node_extra.rs` (`cluster_id()`) |
| `EnableRequest` | `POST /servers/{id}/docker/endpoint` | `api/docker.rs` | `dockercmd.rs` (`--listen` text into `Option<IpAddr>`) |
| `PolicyBody` | `POST /notification-policies`, `PUT …/{id}` | `api/notifications.rs` | `notifycmd` (`--rule` ids; also reads the stored policy into its own body, own enums) |

Options:

- **(a) Parse in the CLI.** The CLI builds the shared struct, so a bad id
  fails before the request with the CLI's own message instead of the
  server's 400. The pinned CLI tests that use ids like `"id1"` change to
  UUIDs. Cost: a changed error text for a mistyped id and about ten test
  lines; no server change.
- **(b) `String` ids in the shared types.** The CLI's behaviour stays, but
  each server handler must parse the ids itself, which edits server code
  beyond the type move, in about fifteen handlers, and the OpenAPI schema loses the
  `uuid` format hint where it had one.

**Recommended: (a).** The id is wrong either way; the CLI says so sooner, and
the types stay as the server's. Needed from the maintainer: choose (a) or (b).

Also not moved, for other reasons (no decision needed now): bodies that hold
or flatten forge-catalog, forge-files or forge-identity types (`ApplyInput`,
`ServiceActionInput`, `AppInput`, `NodeInput`, `PruneInput`,
`StackServiceInput`, `DockerOpInput`, `SystemEmailRequest`, `NewGrant`,
`GrantChanges`, `FabricInput`, `SiteInput`, `ClusterProfile`), bodies that are
not plain data (`NewGrantRequest` and `OpenRequest` with a custom port
deserializer, `ChannelBody` and `Upload` with a redacting `Debug`, stacks
`UpdateInput` with a server-only field), and bodies the CLI sends from the
user's file as they are.

## Track 1: S9 node commands shared with other service crates

- **What is parked.** `node_rpc::NodeRpc` (quick signed commands) and
  `jobs::node_op::NodeOps` (resumable commands from job steps) moved into
  `forge-nodes`, as the ARCHITECTURE map says. The workloads and stacks jobs
  (`deploy`, `docker_op`, `swarm_service`, `swarm_stack`, `swarm_stacks`) use
  them too, so once S10 and S11 extract those areas, `forge-workloads` and
  `forge-stacks` would depend on `forge-nodes`.
- **Why it needs the maintainer.** ARCHITECTURE section 7 says a service crate
  depends on `forge-core` ports only, while S6 already let `forge-nodes`
  depend on `forge-telemetry` (and S9 on `forge-remote`). Either service crates
  may depend on lower service crates without a cycle (and the section says
  so), or the two helpers move to a small shared crate (they need
  `forge-proto` and `forge-jobs`, which `forge-core` must not).
- **Needed.** Choose: allow `forge-workloads`/`forge-stacks` to depend on
  `forge-nodes`, or a shared node-commands crate. Nothing breaks until S10.
