# MCP distribution readiness (MCP-08)

> Labels MCP-01 to MCP-08, AC-… and E2E-… come from the original MCP
> plans. [`mcp-plan.md`](mcp-plan.md) maps them onto the six steps of this
> branch: MCP-01 is step 1, MCP-02 step 2, MCP-04 step 3, MCP-03 and MCP-06
> step 4, MCP-05 step 5, MCP-07 and MCP-08 step 6.

Branch: `feat/mcp`. This report covers listing Forge's MCP endpoint
in public directories. **Nothing has been submitted, registered or
published**, and no account was created. Every listing needs separate
written approval from the owner.

Sources were read on 2026-12-03 from search summaries of the vendors'
pages. They were not read in full. Check each page again before any
submission: vendor programmes change often.

## 1. The constraint that decides everything

Forge is self-hosted. Each customer's MCP endpoint lives at that
customer's own address, so Orbyn has no single endpoint to list. Orbyn
runs no relay, hosted OAuth broker or tenant registry, and adding one
needs its own architecture and security decision (out of scope). A
directory that needs one live, vendor-reviewed URL cannot list Forge.

## 2. Platform by platform

| Platform | What it needs (per source) | Per-customer URL | Go / no-go | Missing / approval needed |
| --- | --- | --- | --- | --- |
| Official MCP Registry ([remote servers](https://modelcontextprotocol.io/registry/remote-servers)) | `server.json`; namespace proven by GitHub org or DNS; remote must be publicly reachable at its URL | Yes: URL template variables (`https://{tenant}.example.com/mcp`) are meant for multi-tenant use | **Conditional go** | Owner approval; confirm a templated host with no default passes validation (`mcp-publisher validate`); `io.github.orbyntech` namespace login by an org owner; P0 evidence from `mcp-qualification.md` |
| Claude connectors directory ([submission](https://claude.com/docs/connectors/building/submission), [review criteria](https://claude.com/docs/connectors/building/review-criteria)) | Team/Enterprise org; working, tested, production remote server; OAuth 2.0; every tool has a title and `readOnlyHint`/`destructiveHint`; privacy policy and docs | No evidence it accepts a URL each user supplies | **No-go** | A reviewable Orbyn-hosted endpoint, which Forge's design rules out. Users add Forge as a **custom connector** instead |
| ChatGPT apps / plugins ([submission](https://developers.openai.com/plugins/deploy/submission), [review](https://developers.openai.com/plugins/deploy/app-review)) | Stable public HTTPS endpoint, live during review, no test or placeholder URL; identity verification; privacy policy | No | **No-go** | Same as Claude. Users connect Forge in developer mode on an eligible workspace |
| Gemini Enterprise custom MCP data store ([setup](https://docs.cloud.google.com/gemini/enterprise/docs/connectors/custom-mcp-server/set-up-custom-mcp-server)) | Admin-configured per app; HTTPS, Streamable HTTP; blocked by an org policy until an admin allows it; tools imported disabled | Yes: each admin enters their own URL | **Direct setup, no listing** | Not a directory. Lab test with an Enterprise tenant (not run) |
| Gemini consumer Connected Apps Platform ([help](https://support.google.com/gemini/answer/17209137)) | Custom apps in a limited state | Unclear | **No-go for now** | Re-check when generally available |

Directory listings generally also need: a privacy policy URL, a support
contact, logo rights, terms acceptance by an authorised signatory, and a
reliability commitment. Orbyn has none of these approved for MCP.

## 3. Recommendation

1. Support every vendor through **direct setup**: the person adds their
   own Forge's `/mcp` URL. This is documented in
   `docs/.../guides/connect-ai-agents.mdx`.
2. Optionally publish the MCP Registry entry (draft:
   `design/mcp/server.json.draft`) once the P0 rows of
   `mcp-qualification.md` pass and the owner approves. It has no live
   endpoint and no default host, so it cannot point anyone at a fake
   server.
3. Do not change the architecture to fit Claude or ChatGPT listings.

## 4. Draft assets

| Asset | Status |
| --- | --- |
| `design/mcp/server.json.draft` | Draft. Not validated: `mcp-publisher` is not installed here, and is a new tool to approve |
| Tool annotations (`readOnlyHint`, `destructiveHint`, titles) | Already served by `/mcp` (MCP-03) |
| Privacy and data-flow text | `concepts/mcp-connectors.md`, "Where your data goes" |
| FAQ and support workflow | Below; for review before any release notes |

## 5. Public claim matrix

Matches `mcp-qualification.md` (all provider rows `NOT_RUN`).

| Claim | Allowed now |
| --- | --- |
| Forge has an MCP endpoint for the legacy and 2026-07-28 protocol revisions, tested with Forge's own tests | Yes, after CI is green |
| Works with Claude, ChatGPT, Gemini, Codex, Cursor, VS Code | No: say "designed for", with setup steps, until each row passes |
| Listed in any directory | No |
| Revoking deletes data already sent to the AI provider | Never |

## 6. FAQ draft (for review)

- **Does Orbyn see my data?** No. The AI app connects straight to your
  Forge. Orbyn runs nothing in between.
- **Where does data go?** To the AI provider whose app you connected,
  under your agreement with that provider.
- **Can I take data back?** Revoking stops further access. It does not
  delete what the provider already received.
- **Why isn't Forge in the Claude or ChatGPT directory?** Those
  directories list one endpoint run by the publisher. Each Forge is yours,
  at your address, so you add it as a custom connector.

Support workflow: users file issues in `orbyntech/forge`; vulnerabilities
go through `SECURITY.md`, never a public issue.

## 7. Approvals requested from the owner

1. Go / no-go on the MCP Registry entry, and who signs in for the
   `io.github.orbyntech` namespace.
2. Approval to install `mcp-publisher` to validate the draft.
3. A privacy policy and support contact, if any listing is approved.
