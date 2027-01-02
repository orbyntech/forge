// Requests of people on nodes (D-336): the ones you can decide first, then
// the ones that wait for somebody else, then what became of the others.
import { ChevronRight, Timer, TriangleAlert, UserCheck } from "lucide-react";

import { MOST_REQUESTS, type RemoteRequest } from "../../api/remoteRequests";
import { useNow } from "../jobMeta";
import { ErrorNote, ago, time } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { Card, FEmpty } from "../ui/forge";
import { CommandLine, KindIcon, NodeLink, Protected, RequestStatus } from "./parts";
import { RequestDrawer } from "./RequestDrawer";
import { approvedText, leftText, requestTitle, statusAt, statusWord } from "./requests";

interface Props {
  items: RemoteRequest[];
  error: unknown;
  id?: string;
  onOpen: (id: string | undefined) => void;
}

export function NodeRequests({ items, error, id, onOpen }: Props) {
  const now = useNow(true, 1_000);
  const waiting = items.filter((r) => statusAt(r, now) === "pending").sort((a, b) => (a.expires_at ?? 0) - (b.expires_at ?? 0));
  const yours = waiting.filter((r) => r.yours);
  const others = waiting.filter((r) => !r.yours);
  const settled = items.filter((r) => statusAt(r, now) !== "pending");

  return (
    <div className="col">
      {error ? (
        <Card flush>
          <ErrorNote error={error} />
        </Card>
      ) : (
        <>
          <Card flush title="Waiting for you" sub={yours.length ? `${yours.length} to decide` : undefined}>
            {yours.length ? (
              <Waiting list={yours} now={now} onOpen={onOpen} />
            ) : (
              <FEmpty icon={<UserCheck className="i" />} title="Nothing to decide">
                When a command rule holds a command or a shell on a node where you may approve, the request appears here.
              </FEmpty>
            )}
          </Card>
          {others.length > 0 && (
            <Card flush title="Waiting for somebody else" sub="Your own requests, and those you cannot decide or decided already.">
              <Waiting list={others} now={now} onOpen={onOpen} />
            </Card>
          )}
          <DataTable
            title="Earlier requests"
            sub={items.length >= MOST_REQUESTS ? `Of the latest ${MOST_REQUESTS} requests. The audit log has all of them.` : undefined}
            rows={settled}
            rowKey={(r) => r.id}
            columns={columns(now)}
            noun="requests"
            storageKey="remote-requests"
            pageSize={10}
            dense
            text={(r) => `${r.requester.name} ${requestTitle(r)} ${r.command ?? ""} ${r.reason}`}
            placeholder="Search person, node, command or reason"
            quick={{ get: (r) => statusAt(r, now), label: (s) => statusWord(s).label, tone: (s) => statusWord(s).tone }}
            onRow={(r) => onOpen(r.id)}
            empty={<FEmpty title="No earlier requests">Requests that were decided, taken back or that ended without an answer are listed here.</FEmpty>}
          />
        </>
      )}
      {id && <RequestDrawer key={id} id={id} onClose={() => onOpen(undefined)} />}
    </div>
  );
}

function Waiting({ list, now, onOpen }: { list: RemoteRequest[]; now: number; onOpen: (id: string) => void }) {
  return (
    <ul className="divide-y divide-line">
      {list.map((r) => (
        <li key={r.id}>
          <button type="button" onClick={() => onOpen(r.id)} className="flex w-full min-w-0 items-center gap-3 px-4 py-2 text-left text-sm-dense transition hover:bg-panel-2 focus-visible:bg-panel-2">
            <KindIcon kind={r.kind} />
            <span className="min-w-0 flex-1">
              <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
                <span className="max-w-full min-w-0 truncate" title={`${r.requester.name}: ${requestTitle(r)}`}>
                  <b>{r.requester.name}</b> <span className="text-muted">·</span> {requestTitle(r)}
                </span>
                {r.protected && <Protected />}
                {r.unusual_characters && (
                  <span className="inline-flex items-center gap-1 text-xs font-medium text-bad">
                    <TriangleAlert aria-hidden className="size-3.5" /> hidden or look-alike characters
                  </span>
                )}
              </span>
              {r.command !== null && <CommandLine text={r.command} />}
              {r.reason && (
                <span className="block truncate text-xs text-muted" title={r.reason}>
                  <bdi>{r.reason}</bdi>
                </span>
              )}
            </span>
            <span className="flex shrink-0 flex-col items-end text-2xs text-muted">
              <span className="flex items-center gap-1 font-mono tabular-nums" title={`Ends without an answer ${time(r.expires_at)}`}>
                <Timer aria-hidden className="size-3.5" /> {leftText(r.expires_at, now)}
              </span>
              <span>{approvedText(r)}</span>
            </span>
            <ChevronRight aria-hidden className="size-3.5 shrink-0 text-faint" />
          </button>
        </li>
      ))}
    </ul>
  );
}

const columns = (now: number): Column<RemoteRequest>[] => [
  { id: "status", header: "Status", sort: (r) => statusWord(statusAt(r, now)).label, cell: (r) => <RequestStatus status={statusAt(r, now)} /> },
  { id: "who", header: "Person", sort: (r) => r.requester.name.toLowerCase(), cell: (r) => <b className="trunc block max-w-40" title={r.requester.name}>{r.requester.name}</b> },
  {
    id: "what",
    header: "Request",
    cell: (r) => (
      <span className="block max-w-md min-w-0">
        <span className="flex min-w-0 items-center gap-1.5">
          <KindIcon kind={r.kind} />
          <span className="min-w-0 truncate" title={requestTitle(r)}>
            {requestTitle({ ...r, node: null })}
          </span>
        </span>
        {r.command !== null && <CommandLine text={r.command} />}
      </span>
    ),
  },
  { id: "node", header: "Node", sort: (r) => r.node?.name.toLowerCase() ?? "", cell: (r) => <NodeLink node={r.node} /> },
  {
    id: "by",
    header: "Decided by",
    cell: (r) => (
      <span className="trunc block max-w-40 text-muted" title={r.decisions.map((d) => `${d.by.name}${d.note ? `: ${d.note}` : ""}`).join("\n") || undefined}>
        {r.decisions.map((d) => d.by.name).join(", ") || "—"}
      </span>
    ),
  },
  {
    id: "asked",
    header: "Asked",
    sort: (r) => -(r.created_at ?? 0),
    cell: (r) => (
      <span className="sm muted" title={time(r.created_at)}>
        {r.created_at ? ago(r.created_at) : "—"}
      </span>
    ),
  },
];
