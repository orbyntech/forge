// The uses of break-glass (D-336) and their review by somebody else.
import { Link } from "@tanstack/react-router";
import { Loader2, Siren } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../../api/access";
import { useMe } from "../../api/hooks";
import { type BreakGlass, useBreakGlass, useReviewBreakGlass } from "../../api/remoteRequests";
import { errorText, useToast } from "../../app/toast";
import { sentence } from "../../lib/format";
import { Meta, MetaGrid } from "../feed/Feed";
import { GranteeLink } from "../team/LoginFindings";
import { Drawer, Input, ago, time } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { FEmpty, Hint, StatusBadge } from "../ui/forge";
import { CommandLine, KindIcon, NodeLink, WholeCommand } from "./parts";
import { LONGEST_REASON, oneLine, reasonProblem, requestTitle } from "./requests";

const what = (g: BreakGlass) => requestTitle({ ...g, minutes: null, container: "", node: null });

const Reviewed = ({ g }: { g: BreakGlass }) => (g.reviewed_at ? <StatusBadge status="reviewed" tone="ok" label="Reviewed" /> : <StatusBadge status="open" tone="bad" label="Not reviewed" />);

const COLUMNS: Column<BreakGlass>[] = [
  { id: "state", header: "Review", sort: (g) => (g.reviewed_at ? 1 : 0), cell: (g) => <Reviewed g={g} /> },
  { id: "who", header: "Person", sort: (g) => g.user.name.toLowerCase(), cell: (g) => <b className="trunc block max-w-40" title={g.user.name}>{g.user.name}</b> },
  {
    id: "what",
    header: "What",
    cell: (g) => (
      <span className="block max-w-sm min-w-0">
        <span className="flex min-w-0 items-center gap-1.5">
          <KindIcon kind={g.kind} />
          <span className="min-w-0 truncate">{what(g)}</span>
        </span>
        {g.command !== null && <CommandLine text={g.command} />}
      </span>
    ),
  },
  { id: "node", header: "Node", sort: (g) => g.node.name.toLowerCase(), cell: (g) => <NodeLink node={g.node} /> },
  {
    id: "reason",
    header: "Reason",
    cell: (g) => (
      <span className="trunc block max-w-xs" title={g.reason}>
        <bdi>{g.reason || "—"}</bdi>
      </span>
    ),
  },
  {
    id: "at",
    header: "When",
    sort: (g) => -(g.at ?? 0),
    cell: (g) => (
      <span className="sm muted" title={time(g.at)}>
        {g.at ? ago(g.at) : "—"}
      </span>
    ),
  },
];

export function BreakGlassList({ id, onOpen }: { id?: string; onOpen: (session: string | undefined) => void }) {
  const [open, setOpen] = useState(true);
  const q = useBreakGlass(open);
  // A link may be to one that was reviewed already.
  const all = useBreakGlass(false);
  const rows = q.data?.items ?? [];
  const shown = id ? (all.data?.items.find((g) => g.session === id) ?? rows.find((g) => g.session === id)) : undefined;

  return (
    <>
      <DataTable
        title="Break-glass"
        sub="Somebody went past an approval in an emergency. Somebody else looks at what they did."
        rows={rows}
        rowKey={(g) => g.session}
        columns={COLUMNS}
        loading={q.isPending}
        error={q.data ? null : q.error}
        noun="uses"
        storageKey="break-glass"
        pageSize={10}
        dense
        text={(g) => `${g.user.name} ${g.node.name} ${g.command ?? ""} ${g.reason}`}
        placeholder="Search person, node, command or reason"
        tools={
          <div className="seg shrink-0" role="group" aria-label="Which uses">
            <button type="button" className={open ? "on" : ""} aria-pressed={open} onClick={() => setOpen(true)}>
              Not reviewed
            </button>
            <button type="button" className={open ? "" : "on"} aria-pressed={!open} onClick={() => setOpen(false)}>
              All
            </button>
          </div>
        }
        onRow={(g) => onOpen(g.session)}
        empty={
          <FEmpty icon={<Siren className="i" />} title={open ? "Nothing to review" : "Break-glass was never used"}>
            {open ? "Every use of break-glass on the nodes you see was reviewed." : "No built-in role may use it: put remote.break_glass in a role of its own and give it to two people by name."}
          </FEmpty>
        }
      />
      {id && (shown || all.isSuccess) && <BreakGlassDrawer key={id} g={shown} onClose={() => onOpen(undefined)} />}
    </>
  );
}

function BreakGlassDrawer({ g, onClose }: { g: BreakGlass | undefined; onClose: () => void }) {
  const history = useMyCapabilities().data?.history_view === true;
  if (!g)
    return (
      <Drawer open onOpenChange={(o) => !o && onClose()} title="Break-glass">
        <FEmpty title="No such use of break-glass">It does not exist, or it is on a node where you may not approve.</FEmpty>
      </Drawer>
    );

  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title={`${what(g)} on ${g.node.name}`} sub={`Break-glass by ${g.user.name}, ${ago(g.at)}`} wide footer={g.reviewed_at ? undefined : <Review g={g} />}>
      <div className="space-y-3 text-sm-dense">
        <Reviewed g={g} />
        {g.command !== null ? <WholeCommand text={g.command} /> : <Hint>A shell: {history ? "the commands typed in it are in the command log, where the node records them." : "somebody who may read the command log can see what was typed in it."}</Hint>}
        <MetaGrid>
          <Meta label="Person">
            <GranteeLink who={g.user} />
          </Meta>
          <Meta label="Reason" wrap>
            <bdi>{g.reason || "—"}</bdi>
          </Meta>
          <Meta label="Node">
            <NodeLink node={g.node} />
          </Meta>
          <Meta label="Account" value={g.account || "—"} mono />
          <Meta label="When" value={`${time(g.at)} · ${ago(g.at)}`} />
          <Meta label="Session" copy={g.session}>
            {history ? (
              <Link to="/audit" search={{ tab: g.command === null ? "commands" : "sent", session: g.session }} className="font-mono text-2xs text-accent hover:underline" title="Show it in the command log">
                {g.session}
              </Link>
            ) : (
              <span className="font-mono text-2xs">{g.session}</span>
            )}
          </Meta>
          {g.reviewed_at && <Meta label="Reviewed" value={`${time(g.reviewed_at)} by ${g.reviewed_by?.name ?? "—"}`} />}
          {g.reviewed_at && (
            <Meta label="Note" wrap>
              <bdi>{g.note || "—"}</bdi>
            </Meta>
          )}
        </MetaGrid>
      </div>
    </Drawer>
  );
}

function Review({ g }: { g: BreakGlass }) {
  const me = useMe().data?.user?.id;
  const review = useReviewBreakGlass();
  const toast = useToast();
  const [note, setNote] = useState("");
  if (g.user.id === me) return <span className="grow xs muted">Somebody else has to review what you did.</span>;
  const problem = reasonProblem(note, true, "note");

  return (
    <form
      className="flex min-w-0 grow items-center gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (!problem) review.mutate({ session: g.session, note: oneLine(note) }, { onSuccess: () => toast("Break-glass reviewed"), onError: (err) => toast(sentence(errorText(err)), "error") });
      }}
    >
      <Input aria-label="What you found" className="min-w-0 flex-1" placeholder="What you found, such as: the restart was right" value={note} onChange={(e) => setNote(e.target.value)} maxLength={LONGEST_REASON} />
      <button type="submit" className="btn pri" disabled={!!problem || review.isPending} title={problem ?? "Closes the alarm"}>
        {review.isPending && <Loader2 className="i animate-spin" />}
        Mark as reviewed
      </button>
    </form>
  );
}
