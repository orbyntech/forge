---
title: Operate AI connectors
description: Turn AI connectors on safely, watch what agents do, stop them fast, and upgrade or restore with connections in place.
sidebar:
  order: 21.5
---

This runbook is for administrators who run Forge with AI connectors (MCP)
turned on. It covers turning them on, watching them, stopping them in an
emergency, and upgrading or restoring Forge with connections in place.

## Before you begin

- You need `user.manage` on the workspace and access to `forge.toml` on
  the Forge server.
- Forge has a pinned public address. Cloud AI apps (Claude, ChatGPT) need
  it on `https` with a trusted certificate.
- Mark production environments as **protected**. Auto mode never runs a
  change in a protected environment without a person's approval.

## Turn connectors on

1. In `forge.toml`, set:

   ```toml
   [mcp]
   enabled = true
   max_mode = "ask"
   ```

   `max_mode = "ask"` keeps every change behind a person's approval. Raise
   it to `auto` only when you accept that changes in unprotected
   environments run without approval.
2. Leave `preview_tools` and `lifecycle_tools` off until you need them.
   Turn `lifecycle_tools` on only after a security reviewer has signed off
   the MCP threat model.
3. Restart Forge.
4. Go to **Profile → Tokens & API keys** → **AI integrations** and check
   that every check passes.

## Watch what agents do

- **Approvals** lists every change an agent asked for, and every change
  that ran directly in auto mode (`kind` `mcp.auto`).
- **Profile → Tokens & API keys** → **AI integrations** shows how many
  connections are active and how many requests wait, for everyone.
- **Connected apps** with **Show everyone's** shows each connection's mode
  and scope; its **Waiting** column counts only your own requests.
- The audit log records `connector.approve`, `connector.revoke`,
  `mcp.tool.denied`, `mcp.approval.request`, `mcp.approval.decide`,
  `mcp.approval.cancel` and, with `audit_reads` on, `mcp.tool.read`.
  `oauth.client.register` shows each new connector, with the person who
  signed in when it named itself by a metadata document.
  Changes an agent makes carry a `via` field naming the connection.
- An approval in the `unknown` state means Forge stopped while the change
  ran. Check the stack or service before anyone asks again; Forge never
  runs it a second time.

## Stop agents in an emergency

Use the fastest step that is enough:

1. **One app:** in **Connected apps**, select **Revoke** on the
   connection. Its tokens stop at once and its waiting requests are
   cancelled.
2. **One kind of app for everyone:** in **Settings → Connectors**, select
   **Revoke** on the registered connector. Every connection made with it
   ends.
3. **All agents:** set `[mcp] enabled = false` and restart Forge. `/mcp`
   stops answering and no waiting request can be approved. Connections are
   kept, so turning it back on restores them; revoke them first if they
   must not come back.

## Upgrade and restore

Connector data lives in the Forge database (tables `agent_connections`,
`approvals`, OAuth clients and tokens), so the usual backup covers it.

- **Upgrade:** follow [Update Forge](/docs/guides/update-forge/). An
  upgrade keeps connections, modes and waiting approvals. Connections made
  before connection scopes existed stay unscoped, so they reach exactly
  what they reached before.
- **Roll back:** restore the backup that the update took. Restoring brings
  back connections and approvals as they were at backup time. A
  connection revoked after the backup is active again, so revoke it again
  after a restore.
- **PostgreSQL:** back up with your usual database tooling before an
  upgrade; Forge's automatic backup covers SQLite only.

## Verify

- **AI integrations** shows every check passing.
- An agent connected in **Ask** mode lists tools and its change requests
  appear on **Approvals**.
- After a revoke, the agent's next call fails with `401`.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| A cloud app cannot connect, a local one can | Forge is on a private address or plain `http` | Publish Forge on a public `https` name; see [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/) |
| Approving returns `409` | The connection was revoked, its mode or scope changed, the target moved, or the tool set was turned off | Ask the agent again if the change is still wanted |
| An approval shows `unknown` | Forge stopped while the change ran | Check the target, then let the agent ask again with a new operation key |
| Agents get "too many requests" | Per-connection limits | Decide waiting approvals; see [MCP limits](/docs/reference/mcp/#limits) |

## Next steps

- [Connect AI agents](/docs/guides/connect-ai-agents/)
- [MCP reference](/docs/reference/mcp/)
- [AI connectors concepts](/docs/concepts/mcp-connectors/)
