// What happened just before and after one event, without the page's filter:
// a search finds the error, this shows what led to it.
import { Loader2 } from "lucide-react";
import { useState } from "react";

import { type EnvPath, serviceFullPath } from "../../api/envPaths";
import { AROUND_MS, type LogEvent, type LogFilter, useEventsAround } from "../../api/logs";
import { Drawer, ErrorNote, Skeleton, time } from "../ui";
import { Segmented } from "../ui/views";
import { EventRow, type RowTools } from "./EventRow";

type Scope = "service" | "container" | "node" | "all";

const FIRST = 15;
const MORE = 50;
/** The largest page the server gives. */
const MOST = 500;
const HOURS = AROUND_MS / 3_600_000;

/** The scopes an event has, the closest first, and what each selects. */
function scopes(e: LogEvent): { id: Scope; label: string; filter: LogFilter }[] {
  return [
    ...(e.service_id ? [{ id: "service" as const, label: "Same service", filter: { services: [e.service_id] } }] : []),
    ...(e.container_name && e.server_id ? [{ id: "container" as const, label: "Same container", filter: { container: e.container_name, nodes: [e.server_id] } }] : []),
    ...(e.server_id ? [{ id: "node" as const, label: "Same node", filter: { nodes: [e.server_id] } }] : []),
    { id: "all" as const, label: "Everything", filter: {} },
  ];
}

export function EventsAround({ e, envOf, tools, onClose }: { e: LogEvent; envOf: (id: string | null) => EnvPath | undefined; tools: RowTools; onClose: () => void }) {
  const choices = scopes(e);
  const [scope, setScope] = useState<Scope>(choices[0]!.id);
  const [newer, setNewer] = useState(FIRST);
  const [older, setOlder] = useState(FIRST);
  const chosen = choices.find((c) => c.id === scope) ?? choices[0]!;
  const around = useEventsAround(e, chosen.filter, newer, older);
  const from = e.service ? serviceFullPath(e.service, envOf(e.environment_id)) : e.container_name;
  const row = (x: LogEvent, here = false) => <EventRow key={x.id} e={x} env={envOf(x.environment_id)} fresh={false} here={here} ctx={{ showSource: false, service: scope === "service" ? (e.service_id ?? undefined) : undefined, node: scope === "node" ? (e.server_id ?? undefined) : undefined }} tools={{ ...tools, filter: chosen.filter }} />;
  const more = (side: "newer" | "older", got: number, asked: number) =>
    got < asked ? (
      <p className="around-end">
        No {side} events within {HOURS} hours.
      </p>
    ) : asked >= MOST ? (
      <p className="around-end">These are the {MOST} nearest. Search with a time range to see more.</p>
    ) : (
      <button type="button" className="around-more" disabled={around.isPlaceholderData} onClick={() => (side === "newer" ? setNewer : setOlder)((n) => Math.min(MOST, n + MORE))}>
        {around.isPlaceholderData && <Loader2 className="i animate-spin" />}
        Show more {side} events
      </button>
    );
  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} wide title="Events around this one" sub={`${time(e.ts)}${from ? ` · ${from}` : ""}`}>
      <div className="around">
        <div className="around-h">
          <Segmented
            label="Which events"
            value={scope}
            options={choices.map(({ id, label }) => ({ id, label }))}
            onChange={(s) => {
              setScope(s);
              setNewer(FIRST);
              setOlder(FIRST);
            }}
          />
          <span className="xs faint">Newest first. The search and the other filters do not apply here.</span>
        </div>
        {around.isPending ? (
          <Skeleton rows={12} />
        ) : around.isError ? (
          <ErrorNote error={around.error} />
        ) : (
          <>
            {more("newer", around.data.newer.length, newer)}
            <ul className="seq-list" role="list">
              {around.data.newer.map((x) => row(x))}
              {row(e, true)}
              {around.data.older.map((x) => row(x))}
            </ul>
            {more("older", around.data.older.length, older)}
          </>
        )}
      </div>
    </Drawer>
  );
}
