---
name: connect-forge
description: Connect Claude to the user's own Orbyn Forge server, or find out why the connection fails. Use when the user wants to set up, connect or sign in to Forge, or when no forge_ tools are available or they answer 401 or 404.
---

# Connect Claude to Forge

Forge is self-hosted: each user has their own address. Never guess it and
never suggest an address the user did not give.

## Steps

1. Ask for the MCP address if you do not have it. It ends in `/mcp`. In the
   Forge console it is under **Profile → Tokens & API keys → AI
   integrations**.
2. Connect it:
   - **Claude Code:** the plugin asks for the address when it is enabled.
     Then the user runs `/mcp`, selects `forge` and signs in.
   - **Claude on the web, desktop or mobile:** the user adds a custom
     connector in the connector settings with the same address, leaves the
     OAuth client fields empty, and connects it.
3. The browser opens Forge's sign-in page, then a consent page. The user
   checks where the browser returns to, and chooses a mode and, if they want,
   the projects and environments Claude may reach. Recommend **Ask** unless
   they only want to look; then recommend **Read-only**.
4. Call `forge_list_nodes` to confirm that it works.

Never ask for a Forge password, an API key or a token. `/mcp` takes none of
them: sign-in happens only in the browser.

## When it fails

| Symptom | Likely cause | What to suggest |
| --- | --- | --- |
| `404` at `/mcp` | MCP is off | An administrator sets `[mcp] enabled = true` in `forge.toml` and restarts Forge |
| `401` | Not signed in, or the connection was revoked | Connect again and sign in |
| Claude on the web cannot reach it, Claude Code can | Forge is not reachable from the internet | Publish Forge over HTTPS on port 443, or use Claude Code |
| Sign-in goes to the wrong address | `public_url` is not the address in use | An administrator sets `public_url` to the exact HTTPS address |

Full guide: https://orbyntech.com/docs/forge/guides/connect-ai-agents/
