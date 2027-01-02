# MCP distribution: how people find and add Forge

This covers listing Forge, free, in the directories of AI apps.
**Nothing has been submitted or published.** The owner submits each listing
from their own account.

The vendors' pages were read in full on 2027-01-02. Check them again on the
day of a submission: these programmes change often.

## 1. The constraint

Forge is self-hosted, so each customer's MCP endpoint is at that customer's
own address and Orbyn has no single endpoint to list. Orbyn runs no relay,
hosted OAuth broker or tenant registry (D-372). Only a listing that takes each
user's own address fits.

## 2. Routes

| Route | Takes the user's own address | Verdict | What is missing |
| --- | --- | --- | --- |
| Own marketplace: this repository ([docs](https://code.claude.com/docs/en/plugin-marketplaces)) | Yes, in Claude Code | **Ready** once `master` has `.claude-plugin/marketplace.json`. No review | A release that carries it |
| Claude plugin directory ([submit](https://claude.com/docs/plugins/submit), [checklist](https://claude.com/docs/plugins/pre-submission-checklist)) | Yes: the checklist accepts a `${user_config.KEY}` address | **Go** | Section 3 |
| Claude connectors directory ([submission](https://claude.com/docs/connectors/building/submission), [authentication](https://claude.com/docs/connectors/building/authentication)) | Yes, as a **URL pattern** | **Later.** Such a listing is published only with the **Verified** label. Anthropic's pages disagree on whether it can be requested, and do not say whether a pattern may match any host name | A reviewable demo Forge; an answer from `mcp-review@anthropic.com` on the pattern |
| ChatGPT plugin directory ([build](https://developers.openai.com/plugins/build/plugins), [submission](https://developers.openai.com/plugins/deploy/submission)) | Only as a **plugin template**, "for trusted developers with whom we have an established relationship" | **Blocked on OpenAI** | Ask OpenAI for template access. An ordinary listing needs one public server on a domain Orbyn proves it owns |
| Official MCP Registry ([remote servers](https://modelcontextprotocol.io/registry/remote-servers)) | Yes, as URL variables; the page shows none for a whole host name | **Conditional** | `design/mcp/server.json.draft` validated with `mcp-publisher`; sign-in as an owner of `orbyntech` |
| Claude desktop extensions (MCPB) | | **Closed** to new listings | |

### What each Claude app does with the plugin

From [platform support](https://claude.com/docs/plugins/platform-support):

| App | Skills | Connection |
| --- | --- | --- |
| Claude Code | Load | Asks for the address when the plugin is enabled |
| Claude on the web, desktop chat and mobile | Load | Ignored, because the user supplies the address. They add a custom connector; the `connect-forge` skill says how |
| Cowork | Load | Ignored: Cowork does not ask for the address. Same custom connector |

## 3. Submit to the Claude plugin directory

What the owner needs first:

1. A paid Claude plan; on Team or Enterprise, the **Owner** role.
2. A GitHub account connected to claude.ai that can push to
   `orbyntech/forge`.
3. A privacy policy page on `https`. `orbyntech.com` has none: it answers
   every path with the home page. Set its address as `privacyPolicyUrl` in
   `plugin.json`; `claude plugin validate` warns until then. A terms page
   (`termsOfServiceUrl`) is optional.
4. A contact email for Anthropic.

Then:

1. Merge this work and release it, so `master` has the plugin.
2. Run the Claude Code row of [`mcp-qualification.md`](mcp-qualification.md).
3. From the repository root, run
   `claude plugin validate ./scripts/packaging/claude-plugin`.
4. Open <https://claude.ai/directory/manage>, select **Submit new**, then
   **Plugin bundle**.
5. Enter repository `orbyntech/forge` and plugin path
   `scripts/packaging/claude-plugin`. Leave the branch empty, for `master`.
6. Select **Validate**, answer the data handling questions, accept the four
   acknowledgements, and select **Submit for review**.

Draft answers on data handling, to confirm: the plugin stores no personal
data; it sends data only to the address the user enters; Orbyn receives and
keeps nothing; it is not meant for people under 18.

## 4. Ask OpenAI

Until OpenAI grants template access, people add Forge to ChatGPT by hand in
developer mode, as the setup guide shows. The request should say that Forge is
open source and self-hosted, that each customer's server supports OAuth with
client metadata documents and dynamic registration, and that the template is
`https://{forge_host}/mcp`. Ask whether a placeholder may stand for the whole
host name: their examples keep part of it fixed.

OpenAI also requires a verified business identity, a logo, privacy, terms,
support and website pages, five positive and three negative test cases, and a
demo recording.

## 5. Claims allowed now

Matches [`mcp-qualification.md`](mcp-qualification.md).

| Claim | Allowed |
| --- | --- |
| Forge has an MCP endpoint for the legacy and 2026-07-28 protocol revisions, tested with Forge's own tests | Yes, when CI is green |
| Works with Claude, ChatGPT, Gemini, Codex, Cursor, VS Code | Only once that row passes. Until then: "designed for", with setup steps |
| Listed in a directory | Only once it is |
| Revoking deletes data already sent to the AI provider | Never |
