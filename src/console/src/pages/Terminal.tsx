import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { type Server, nodeName } from "../api/types";
import { Clock, ExternalLink, SquareTerminal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

import { useClusters, useMe, useServers } from "../api/hooks";
import { useMyNodes } from "../api/loginGrants";
import { useCrumbs } from "../app/crumbs";
import { sentence } from "../lib/format";
import { isShell, useTerminals } from "../app/terminals";
import { AskMoreTime } from "../components/approvals/AskMoreTime";
import { closedElsewhere } from "../components/terminal/accountChoice";
import { PageHead } from "../components/ui/forge";
import { Pager, usePaged } from "../components/Pager";
import { Badge, Button, Empty, ErrorNote, Panel, SearchInput, Skeleton, Status, Table, Td } from "../components/ui";

/**
 * Terminal launcher. Sessions themselves live in the bottom panel (they keep
 * running while you navigate) or in pop-out windows.
 */
export function TerminalPage() {
  useCrumbs([{ label: "Terminal" }]);
  const search = useSearch({ from: "/terminal" });
  const navigate = useNavigate();
  const nodesQ = useServers();
  const nodes = useMemo(() => nodesQ.data ?? [], [nodesQ.data]);
  const clusters = useClusters().data ?? [];
  const me = useMe().data;
  const t = useTerminals();
  const shells = t.sessions.filter(isShell);
  const [q, setQ] = useState("");
  const access = useMyNodes().data;
  const [asking, setAsking] = useState<{ id: string; name: string } | null>(null);

  // Deep link: /terminal?node=<id>&login=<user> opens a session once; without a login it asks which account.
  const opened = useRef(false);
  useEffect(() => {
    const n = nodes.find((x) => x.id === search.node);
    if (opened.current || !n) return;
    opened.current = true;
    t.open(n, search.login);
    void navigate({ to: "/terminal", search: {}, replace: true });
  }, [search.node, search.login, nodes, t, navigate]);

  const usable = nodes.filter((n) => n.status !== "revoked");
  const closed = nodesQ.isSuccess ? closedElsewhere(access, nodes) : [];
  const needle = q.trim().toLowerCase();
  const rows = usable.filter((n) => `${nodeName(n)} ${n.hostname}`.toLowerCase().includes(needle));
  const paged = usePaged(rows, { reset: needle });

  return (
    <>
      <PageHead
        title="Terminal"
        sub="SSH into any node. Sessions open in the panel at the bottom and stay connected while you move around the console; pop one out into its own window when you need more room."
      />
      <div className="grid gap-4 xl:grid-cols-12">
        <div className="xl:col-span-8">
          <Panel
            title="Connect to a node"
            actions={<SearchInput value={q} onChange={setQ} placeholder="Filter nodes" />}
          >
            {nodesQ.isError ? (
              <ErrorNote error={nodesQ.error} />
            ) : nodesQ.isLoading ? (
              <Skeleton />
            ) : rows.length === 0 ? (
              <Empty icon={<SquareTerminal className="size-5" />} title={usable.length ? "No node matches" : "No nodes"}>
                {usable.length ? "Change the filter above." : "Add a node first."}
              </Empty>
            ) : (
              <>
              <Table head={["Node", "Status", "Cluster", ""]}>
                {paged.rows.map((n) => (
                  <NodeRow key={n.id} n={n} cluster={clusters.find((c) => c.id === n.cluster_id)?.name ?? "None"} closed={access?.get(n.id)?.closed} onConnect={() => t.open(n)} onMoreTime={() => setAsking({ id: n.id, name: nodeName(n) })} />
                ))}
              </Table>
              <Pager paged={paged} />
              </>
            )}
            {closed.length > 0 && (
              <ul aria-label="Nodes with a closed access window" className="divide-y divide-line border-t border-line">
                {closed.map((n) => (
                  <li key={n.id} className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 px-4 py-2 text-sm-dense">
                    <Clock aria-hidden className="size-3.5 shrink-0 text-warn" />
                    <span className="min-w-0 truncate font-medium" title={n.name}>
                      {n.name}
                    </span>
                    <Badge tone="warn">closed now</Badge>
                    <MoreTimeButton onClick={() => setAsking(n)} />
                    <span className="w-full text-2xs text-muted">{n.why}</span>
                  </li>
                ))}
              </ul>
            )}
          </Panel>
        </div>
        <div className="xl:col-span-4">
          <Panel title={`Open sessions (${shells.length})`} description={me && !me.mfa ? "Sessions require an MFA-verified sign-in." : "Certificates are valid for five minutes; every session is audited."}>
            <ul className="divide-y divide-line">
              {shells.map((s) => (
                <li key={s.key} className="flex items-center gap-2 px-4 py-2 text-sm-dense">
                  <button
                    className="min-w-0 flex-1 truncate text-left font-mono text-xs hover:text-accent"
                    onClick={() => {
                      if (s.detached) window.open("", `forge-term-${s.key}`)?.focus();
                      else {
                        t.activate(s.key);
                        t.setDock({ open: true });
                      }
                    }}
                  >
                    {s.login}@{s.hostname}
                  </button>
                  {s.detached ? <Badge tone="accent">window</Badge> : <Badge>panel</Badge>}
                  {!s.detached && (
                    <button aria-label="Open in a separate window" className="text-faint hover:text-fg" onClick={() => t.detach(s.key)}>
                      <ExternalLink className="size-4" />
                    </button>
                  )}
                  <button aria-label="Close session" className="text-faint hover:text-bad" onClick={() => t.close(s.key)}>
                    <X className="size-4" />
                  </button>
                </li>
              ))}
              {shells.length === 0 && <li className="px-4 py-6 text-muted">No open sessions.</li>}
            </ul>
          </Panel>
        </div>
      </div>
      {asking && <AskMoreTime node={asking} onClose={() => setAsking(null)} />}
    </>
  );
}

function MoreTimeButton({ onClick }: { onClick: () => void }) {
  return (
    <button type="button" className="text-2xs font-medium text-accent hover:underline" title="Within an hour after your window closed; somebody else decides" onClick={onClick}>
      Ask for more time
    </button>
  );
}

/** One node; `closed` says why it cannot be opened at this hour. */
function NodeRow({ n, cluster, closed, onConnect, onMoreTime }: { n: Server; cluster: string; closed?: string | null; onConnect: () => void; onMoreTime: () => void }) {
  return (
    <tr className="hover:bg-panel-2/60">
      <Td>
        <Link to="/nodes/$nodeId" params={{ nodeId: n.id }} className="mr-2 font-medium hover:text-accent">
          {nodeName(n)}
        </Link>
        <Badge tone={n.role === "control" ? "accent" : "muted"}>{n.role === "control" ? "Control" : "Worker"}</Badge>
        {closed && <span className="mt-0.5 block max-w-md text-2xs text-warn">{sentence(closed)} <MoreTimeButton onClick={onMoreTime} /></span>}
      </Td>
      <Td>
        <Status value={n.status} />
      </Td>
      <Td className="text-muted">{cluster}</Td>
      <Td className="text-right">
        <Button variant="primary" onClick={onConnect} disabled={!!closed} title={closed ? "Your access window is closed" : "Choose an account and connect"}>
          <SquareTerminal className="size-4" /> Connect
        </Button>
      </Td>
    </tr>
  );
}
