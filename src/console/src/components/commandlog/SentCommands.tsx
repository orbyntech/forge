// The Sent commands tab: single commands somebody ran on a node with
// `forge nodes exec`, and what became of them.
import { FileVideo, SquareChevronRight } from "lucide-react";
import { useMemo, useState } from "react";

import { type TerminalSession, useTerminalSessions } from "../../api/commandLog";
import { QueryInput } from "../filters/QueryInput";
import { CopyIcon, Switch, bytes, duration } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { FEmpty, Pill } from "../ui/forge";
import { Dash, type LogPlaces, Person, When, Where } from "./cells";
import { Filters, NoMatch, Older, type TabProps, isFiltered, refusal } from "./LogParts";
import { sentResult } from "./outcome";
import { SentDrawer } from "./SentDrawer";

export function SentCommands({ filter: given, places, go }: TabProps) {
  // This tab has one kind, whatever the tab before it was limited to.
  const filter = useMemo(() => ({ ...given, kind: undefined }), [given]);
  const [live, setLive] = useState(false);
  const q = useTerminalSessions({ ...filter, kind: "exec" }, live);
  const [open, setOpen] = useState<TerminalSession | null>(null);
  const columns = useMemo(() => sentColumns(places), [places]);
  const rows = q.data?.pages.flatMap((p) => p.items) ?? [];
  const blocked = refusal(q.error);

  return (
    <>
      <div className="mb-3 space-y-2">
        <QueryInput
          key={filter.q ?? ""}
          value={filter.q ?? ""}
          onRun={(text) => {
            setLive(false);
            if (text.trim() !== (filter.q?.trim() ?? "")) go({ ...filter, q: text });
            else void q.refetch();
          }}
          loading={q.isFetching}
          live={live}
          liveDisabled={q.isSuccess ? undefined : "Waiting for the first page"}
          onLive={setLive}
          label="Search sent commands"
          placeholder="Text in the command  (Enter to run)"
          noun="commands"
          liveEvery="5 seconds"
        />
        <Filters filter={filter} go={go} seen={rows} oneKind>
          <Switch checked={!!filter.failed} onChange={(failed) => go({ ...filter, failed })} label={<span className="text-xs">Only failed or not known</span>} title="Commands that did not end with exit status 0, or whose exit status did not come back" />
          <Switch checked={!!filter.recording} onChange={(recording) => go({ ...filter, recording })} label={<span className="text-xs">Only with kept output</span>} title="Commands whose output is kept, by a command rule or because they ran in a terminal" />
        </Filters>
      </div>
      {blocked ?? (
        <>
          <DataTable
            rows={rows}
            rowKey={(s) => s.id}
            columns={columns}
            noun="commands"
            storageKey="sent-commands"
            pageSize={25}
            dense
            loading={q.isPending}
            error={q.error}
            onRow={setOpen}
            empty={
              isFiltered(filter) || filter.range !== "all" ? (
                <NoMatch noun="sent commands" go={go} />
              ) : (
                <FEmpty icon={<SquareChevronRight className="i" />} title="No commands sent yet">
                  Send one with <code className="font-mono">forge nodes exec</code> and it is listed here with its result.
                </FEmpty>
              )
            }
          />
          <Older q={q} loaded={rows.length} noun="commands" />
        </>
      )}
      {open && <SentDrawer s={open} places={places} onClose={() => setOpen(null)} />}
    </>
  );
}

/** Milliseconds it ran, or `null` while it runs. */
const took = (s: TerminalSession) => (s.ended_at && s.started_at ? s.ended_at - s.started_at : null);

export function sentColumns(places: LogPlaces): Column<TerminalSession>[] {
  return [
    { id: "when", header: "When", sort: (s) => -s.started_at, cell: (s) => <When at={s.started_at} /> },
    { id: "person", header: "Person", sort: (s) => s.person, cell: (s) => <PersonFrom s={s} /> },
    {
      id: "node",
      header: "Node",
      sort: (s) => s.node.name,
      cell: (s) => (
        <span className="block max-w-40 min-w-0">
          <Where s={s} places={places} />
        </span>
      ),
    },
    { id: "account", header: "Account", sort: (s) => s.login, cell: (s) => <span className="mono xs">{s.login || "—"}</span> },
    { id: "command", header: "Command", cell: (s) => <SentText s={s} /> },
    { id: "exit", header: "Exit", sort: (s) => s.outcome?.exit_status ?? -1, cell: (s) => <Result s={s} /> },
    { id: "took", header: "Took", sort: (s) => took(s) ?? Number.MAX_SAFE_INTEGER, cell: (s) => <span className="mono xs">{duration(took(s))}</span> },
    { id: "data", header: "Data", sort: (s) => (s.outcome ? s.outcome.bytes_in + s.outcome.bytes_out : -1), cell: (s) => <Data s={s} /> },
  ];
}

/** Who sent it, and under it the address they came from. */
const PersonFrom = ({ s }: { s: TerminalSession }) => (
  <span className="block">
    <span className="block">
      <Person s={s} />
    </span>
    <span className="block font-mono text-2xs text-faint select-all" title="The address it was sent from">
      {s.source_ip || "—"}
    </span>
  </span>
);

function SentText({ s }: { s: TerminalSession }) {
  if (!s.sent) return <span className="faint xs" title="This entry does not hold the command">—</span>;
  return (
    <span className="flex w-[clamp(10rem,15vw,44rem)] max-w-full min-w-0 items-center gap-1">
      <code className="min-w-0 truncate font-mono text-xs select-text" title={s.sent.text}>
        {s.sent.text || "—"}
      </code>
      {s.sent.truncated && (
        <Pill tone="warn" title="The command was longer than Forge keeps">
          cut short
        </Pill>
      )}
      {s.recording && (
        <span className="shrink-0 text-faint" role="img" aria-label="What it showed is kept" title="What it showed is kept; select the row to watch it">
          <FileVideo aria-hidden className="size-3.5" />
        </span>
      )}
      {s.sent.text && <CopyIcon text={s.sent.text} label="Copy command" className="-my-1" />}
    </span>
  );
}

function Result({ s }: { s: TerminalSession }) {
  const r = sentResult(s);
  return (
    <Pill tone={r.tone} title={r.why}>
      {r.label}
    </Pill>
  );
}

/** What went to the command, and what came back. */
function Data({ s }: { s: TerminalSession }) {
  if (!s.outcome) return <Dash />;
  const { bytes_in, bytes_out } = s.outcome;
  return (
    <span className="mono xs block whitespace-nowrap" title={`${bytes(bytes_in)} sent to the command, ${bytes(bytes_out)} came back`}>
      <span className="block">
        <span className="faint">↓</span> {bytes(bytes_in)}
      </span>
      <span className="block">
        <span className="faint">↑</span> {bytes(bytes_out)}
      </span>
    </span>
  );
}
