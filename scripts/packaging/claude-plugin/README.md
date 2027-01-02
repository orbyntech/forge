# Orbyn Forge for Claude

Look at and operate your own [Orbyn Forge](https://github.com/orbyntech/forge)
from Claude. Forge is a free, open-source (Apache-2.0) orchestration layer for
Windows and Linux fleets that you run on your own server.

With this plugin Claude can list your nodes, services, stacks and jobs, read
logs and alarms, and ask to restart a service or roll out a release.

## What you need

- A running Forge with its MCP endpoint turned on (`[mcp] enabled = true`).
- A Forge account. Claude acts with your permissions and no more.
- The address of your MCP endpoint, such as `https://forge.example.com/mcp`.

The [setup guide](https://orbyntech.com/docs/forge/guides/connect-ai-agents/)
covers each step.

## Set up

Install it in Claude Code:

```
/plugin install orbyn-forge --marketplace orbyntech/forge
```

**Claude Code** asks for the address when you enable the plugin. Then run
`/mcp`, select the `forge` server and sign in to Forge in your browser.

**Claude on the web, desktop and mobile** does not ask for the address. Add
Forge as a custom connector with the same address; the plugin's skills then
use it. Forge must be reachable from the internet over HTTPS for this.

## What Claude may change

You choose a mode when you approve the connection in Forge:

- **Read-only**: Claude looks and changes nothing.
- **Ask**: every change waits until you approve it in the Forge console.
- **Auto**: reversible changes in unprotected environments run directly.
  Protected environments and destructive changes still wait for you.

Every change is in Forge's audit log under your name and the connector's. You
can revoke the connection in Forge at any time.

## Where your data goes

Claude connects to your Forge and to nothing else. Orbyn runs no service in
between and receives nothing. What Claude reads from your Forge, such as log
lines and file contents, is sent to Anthropic as part of your conversation.

The plugin holds no credentials, hooks or scripts.

## Help

Open an issue at <https://github.com/orbyntech/forge/issues>. Report security
problems privately, as `SECURITY.md` in that repository describes.
