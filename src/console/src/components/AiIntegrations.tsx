import { Bot, CircleCheck, CircleX } from "lucide-react";
import { useState } from "react";

import { modeLabel, useMcpStatus } from "../api/connectors";
import { Badge, CopyIcon, Empty, ErrorNote, Panel, Skeleton } from "./ui";

/** Where an app runs decides whether it can reach a private Forge. */
type Reach = "cloud" | "local";

interface Provider {
  id: string;
  name: string;
  reach: Reach;
  /** Steps; `{url}` becomes the MCP address. */
  steps: string[];
  /** Configuration to paste, if the app takes a file or a command. */
  snippet?: string;
  caveat?: string;
}

const PROVIDERS: Provider[] = [
  {
    id: "claude",
    name: "Claude (web and desktop)",
    reach: "cloud",
    steps: ["Open Settings > Connectors and choose Add custom connector.", "Paste the address below and add it.", "Choose Connect, then approve Forge's consent page."],
    caveat: "Custom connectors depend on your Claude plan; on Team and Enterprise an owner may have to add them first.",
  },
  {
    id: "claude-code",
    name: "Claude Code",
    reach: "local",
    steps: ["Run the command below.", "In Claude Code, run /mcp and choose forge to sign in."],
    snippet: "claude mcp add --transport http forge {url}",
  },
  {
    id: "chatgpt",
    name: "ChatGPT",
    reach: "cloud",
    steps: ["Turn on developer mode under Settings > Apps & Connectors > Advanced.", "Create a connector with the address below.", "Approve Forge's consent page when ChatGPT opens it."],
    caveat: "Custom connectors depend on your ChatGPT plan, and a workspace admin may have to allow them.",
  },
  {
    id: "gemini-cli",
    name: "Gemini CLI",
    reach: "local",
    steps: ["Add this to ~/.gemini/settings.json.", "In Gemini CLI, run /mcp auth forge to sign in."],
    snippet: '{\n  "mcpServers": {\n    "forge": { "httpUrl": "{url}" }\n  }\n}',
    caveat: "The Gemini app (gemini.google.com) does not take custom MCP servers; use Gemini CLI.",
  },
  {
    id: "codex",
    name: "Codex CLI",
    reach: "local",
    steps: ["Add this to ~/.codex/config.toml.", "Run codex mcp login forge to sign in."],
    snippet: '[mcp_servers.forge]\nurl = "{url}"',
    caveat: "Remote HTTP servers need a recent Codex version.",
  },
  {
    id: "vscode",
    name: "VS Code",
    reach: "local",
    steps: ["Add this to .vscode/mcp.json.", "Start the server from the file and sign in when asked."],
    snippet: '{\n  "servers": {\n    "forge": { "type": "http", "url": "{url}" }\n  }\n}',
  },
  {
    id: "cursor",
    name: "Cursor",
    reach: "local",
    steps: ["Add this to ~/.cursor/mcp.json.", "Open Cursor's MCP settings and sign in to forge."],
    snippet: '{\n  "mcpServers": {\n    "forge": { "url": "{url}" }\n  }\n}',
  },
];

const URL_PLACEHOLDER = "<forge-url>/mcp";

/**
 * Settings → AI integrations (MCP-05): the address agents use, Forge's own
 * checks of its setup, and how to add Forge to each AI app. Settings are
 * read-only here: they live in forge.toml and need a restart.
 */
export function AiIntegrationsPanel() {
  const q = useMcpStatus();
  const st = q.data;
  const [open, setOpen] = useState<string>();

  if (q.isLoading) {
    return (
      <Panel title="AI integrations">
        <Skeleton rows={3} />
      </Panel>
    );
  }

  if (!st || st.status === "off") {
    return (
      <Panel title="AI integrations">
        <Empty icon={<Bot className="size-5" />} title="Not available">
          This Forge does not report its AI connector setup. It may be an older version.
        </Empty>
      </Panel>
    );
  }

  if (st.status !== "ok") {
    return (
      <Panel title="AI integrations">
        <ErrorNote error={st.error || "Could not load the AI connector setup."} />
      </Panel>
    );
  }

  const url = st.url ?? URL_PLACEHOLDER;
  const cloudReachable = st.checks.every((c) => c.ok);

  return (
    <Panel
      title="AI integrations"
      description="Connect Claude, ChatGPT, Gemini CLI or an IDE to Forge over MCP. Each app signs in as you and you approve it on a consent page."
    >
      <div className="space-y-3 px-4 py-3 text-[13px]">
        <div>
          <div className="mb-1 text-[11px] font-medium tracking-wide text-faint uppercase">MCP address</div>
          {st.url ? (
            <div className="flex min-w-0 items-center gap-1">
              <code className="min-w-0 flex-1 truncate rounded border border-line bg-panel-2 px-2 py-1 font-mono text-[12px] select-all">{st.url}</code>
              <CopyIcon text={st.url} label="Copy MCP address" />
            </div>
          ) : (
            <p className="text-xs text-warn">No address yet: Forge needs a pinned public address first (see the checks).</p>
          )}
        </div>

        <div>
          <div className="mb-1 text-[11px] font-medium tracking-wide text-faint uppercase">Checks made inside Forge</div>
          <ul className="space-y-1" aria-label="Setup checks">
            {st.checks.map((c) => (
              <li key={c.id} className="flex items-start gap-1.5 text-xs">
                {c.ok ? <CircleCheck className="mt-0.5 size-3.5 shrink-0 text-ok" aria-hidden /> : <CircleX className="mt-0.5 size-3.5 shrink-0 text-warn" aria-hidden />}
                <span>
                  <span className="sr-only">{c.ok ? "Passed: " : "Needs attention: "}</span>
                  {c.detail}
                </span>
              </li>
            ))}
          </ul>
          <p className="mt-1 text-[11px] text-faint">Forge does not contact AI providers, so it cannot confirm that they reach this address.</p>
        </div>

        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 text-xs">
          <dt className="text-muted">Highest mode</dt>
          <dd>{modeLabel(st.max_mode)}</dd>
          {st.admin && (
            <>
              <dt className="text-muted">Active connections</dt>
              <dd className="tabular-nums">{st.admin.active_connections}</dd>
              <dt className="text-muted">Waiting for approval</dt>
              <dd className="tabular-nums">{st.admin.pending_approvals}</dd>
              <dt className="text-muted">Registrations per hour</dt>
              <dd className="tabular-nums">{st.admin.registrations_per_hour}</dd>
              <dt className="text-muted">Preview read tools</dt>
              <dd>{st.admin.preview_tools ? "On" : "Off"}</dd>
              <dt className="text-muted">Release and service tools</dt>
              <dd className={st.admin.lifecycle_tools ? "text-warn" : undefined}>{st.admin.lifecycle_tools ? "On" : "Off"}</dd>
              <dt className="text-muted">Audit sensitive reads</dt>
              <dd>{st.admin.audit_reads ? "On" : "Off"}</dd>
              {st.admin.metadata_allow_local && (
                <>
                  <dt className="text-muted">Local metadata</dt>
                  <dd className="text-warn">Allowed (labs only)</dd>
                </>
              )}
            </>
          )}
        </dl>
        {st.admin && (
          <p className="text-[11px] text-faint">
            These come from the <code className="font-mono">[mcp]</code> section of <code className="font-mono">forge.toml</code>. Change them there and restart Forge.
          </p>
        )}

        <div>
          <div className="mb-1 text-[11px] font-medium tracking-wide text-faint uppercase">Add Forge to an app</div>
          <ul className="divide-y divide-line rounded-md border border-line">
            {PROVIDERS.map((p) => {
              const expanded = open === p.id;
              const blocked = p.reach === "cloud" && !cloudReachable;
              const snippet = p.snippet?.replaceAll("{url}", url);
              return (
                <li key={p.id}>
                  <button
                    type="button"
                    aria-expanded={expanded}
                    onClick={() => setOpen(expanded ? undefined : p.id)}
                    className="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-panel-2 focus-visible:ring-2 focus-visible:ring-accent/50 focus-visible:outline-none"
                  >
                    <span className="flex-1 font-medium">{p.name}</span>
                    <Badge tone={p.reach === "cloud" ? "accent" : "muted"}>{p.reach === "cloud" ? "Runs in the cloud" : "Runs on your machine"}</Badge>
                  </button>
                  {expanded && (
                    <div className="space-y-1.5 px-3 pb-3 text-xs">
                      {blocked && (
                        <p className="text-warn">
                          This app connects from its provider's servers. It needs an https address they can reach; fix the checks above first.
                        </p>
                      )}
                      <ol className="list-decimal space-y-0.5 pl-4">
                        {p.steps.map((s) => (
                          <li key={s}>{s}</li>
                        ))}
                      </ol>
                      {snippet ? (
                        <div className="flex items-start gap-1">
                          <pre className="min-w-0 flex-1 overflow-x-auto rounded border border-line bg-panel-2 px-2 py-1 font-mono text-[11px] select-all">{snippet}</pre>
                          <CopyIcon text={snippet} label={`Copy ${p.name} configuration`} />
                        </div>
                      ) : (
                        <div className="flex items-center gap-1">
                          <code className="min-w-0 flex-1 truncate rounded border border-line bg-panel-2 px-2 py-1 font-mono text-[11px] select-all">{url}</code>
                          <CopyIcon text={url} label="Copy MCP address" />
                        </div>
                      )}
                      {p.caveat && <p className="text-muted">{p.caveat}</p>}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
          <p className="mt-1 text-[11px] text-faint">Menus change between app versions. No step needs a token: each app signs in through Forge's consent page.</p>
        </div>
      </div>
    </Panel>
  );
}
