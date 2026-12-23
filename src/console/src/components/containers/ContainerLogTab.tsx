import { Link } from "@tanstack/react-router";
import { ExternalLink, Loader2, Search, SearchX } from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";

import { analyticsUnavailable } from "../../api/analytics";
import { type LogFilter, useLogEvents } from "../../api/logs";
import { LEVEL } from "../logs/levels";
import { CopyButton, ErrorNote, Segmented, Select, Skeleton, time } from "../ui";
import { FEmpty, Hint } from "../ui/forge";
import type { OutputLine } from "./logLines";
import { useContainerOwner, type ContainerOwner } from "./owner";
import { useLiveLines } from "./useLiveLines";

/** Most rows drawn at once; the filter searches every loaded line. */
const SHOWN = 1000;
const nf = new Intl.NumberFormat();
const VIEWS = [
  { id: "stored", label: "Stored" },
  { id: "live", label: "Live" },
] as const;
type View = (typeof VIEWS)[number]["id"];

interface Props {
  server: string;
  name: string;
  containerId: string;
  labels: Record<string, string> | null | undefined;
}

/**
 * A container's output. Forge stores it only for services marked "Collect
 * output in Forge" (D-191); with nothing stored this opens on the live output
 * of the node and says why.
 */
export function ContainerLogTab({ server, name, containerId, labels }: Props) {
  const [picked, setPicked] = useState<View>();
  const filter: LogFilter = useMemo(() => ({ nodes: [server], container: name, source: "container" }), [server, name]);
  const events = useLogEvents(filter);
  const { owner, ready } = useContainerOwner(name, labels);
  const off = analyticsUnavailable(events.error);

  if (events.isPending) return <Skeleton rows={8} />;

  // Oldest first, like the live lines.
  const stored: OutputLine[] = (events.data?.pages ?? [])
    .flatMap((p) => p.events)
    .map((e) => ({ key: e.id, ts: e.ts, level: e.level, text: e.message }))
    .reverse();
  const view: View = stored.length ? (picked ?? "stored") : "live";
  const tools = stored.length > 0 && <Segmented label="Source" value={view} options={VIEWS} onChange={setPicked} />;

  if (view === "live") {
    return (
      <>
        {stored.length === 0 && (
          <div className="mb">
            {events.isError && !off ? <ErrorNote error={events.error} /> : <Hint>{off ? <><b>Read from the node, not stored.</b> {off}</> : <WhyNotStored owner={owner} ready={ready} />}</Hint>}
          </div>
        )}
        <Live server={server} containerId={containerId} tools={tools} />
      </>
    );
  }

  return (
    <Lines
      lines={stored}
      tools={
        <>
          {tools}
          <Link to="/logs" search={{ node: server, container: name, source: "container" }} className="fbtn">
            <ExternalLink className="i" />
            <span>Open in Logs</span>
          </Link>
        </>
      }
      foot={
        <>
          {events.isFetchNextPageError && <span className="sm text-bad">Could not load older lines.</span>}
          {events.hasNextPage && (
            <button type="button" className="btn sm" disabled={events.isFetchingNextPage} onClick={() => void events.fetchNextPage()}>
              {events.isFetchingNextPage && <Loader2 className="i animate-spin" />}
              Load older lines
            </button>
          )}
        </>
      }
    />
  );
}

function WhyNotStored({ owner, ready }: { owner: ContainerOwner; ready: boolean }) {
  const lead = <b>Read from the node, not stored.</b>;
  if (owner?.kind === "stack" || (owner?.kind === "app" && owner.app.runtime === "compose-service"))
    return <>{lead} Forge does not keep the output of stack containers. These lines are gone when the container is removed.</>;
  if (owner?.kind === "app") {
    const settings = <Link to="/services/$serviceId" params={{ serviceId: owner.id }} search={{ tab: "settings" }}>{owner.name} › Settings</Link>;
    return owner.app.spec?.collect_logs === true ? (
      <>{lead} Collection is on for {owner.name}, but nothing from this container has arrived yet. The node may have collection turned off (node <b>Details</b> → Container telemetry).</>
    ) : (
      <>{lead} Collection is off for {owner.name}. Turn on <b>Collect output in Forge</b> in {settings} to search older lines.</>
    );
  }
  return ready ? <>{lead} Forge keeps output only for its own services. Adopt this container to collect it.</> : lead;
}

function Live({ server, containerId, tools }: { server: string; containerId: string; tools: ReactNode }) {
  const [tail, setTail] = useState(500);
  const [follow, setFollow] = useState(true);
  const { lines, error, loading } = useLiveLines(server, containerId, tail, follow);

  return (
    <>
      {error && (
        <div className="mb">
          <ErrorNote error={error} />
        </div>
      )}
      <Lines
        lines={lines}
        loading={loading}
        live={follow}
        tools={
          <>
            {tools}
            <Select className="w-auto" value={tail} onChange={(e) => setTail(Number(e.target.value))} aria-label="Lines">
              {[100, 500, 2000, 5000].map((n) => (
                <option key={n} value={n}>
                  Last {nf.format(n)} lines
                </option>
              ))}
            </Select>
            <button type="button" className={`fbtn live ${follow ? "on" : ""}`} aria-pressed={follow} title="Follow new output, also across restarts" onClick={() => setFollow(!follow)}>
              <span className="ldot" />
              <span>Follow</span>
            </button>
          </>
        }
      />
    </>
  );
}

/** The lines, newest first, with a filter and a copy button. */
function Lines({ lines, tools, foot, loading, live }: { lines: OutputLine[]; tools: ReactNode; foot?: ReactNode; loading?: boolean; live?: boolean }) {
  const [find, setFind] = useState("");
  const needle = find.trim().toLowerCase();
  const hits = needle ? lines.filter((l) => l.text.toLowerCase().includes(needle)) : lines;
  const shown = hits.slice(-SHOWN).reverse();

  return (
    <section className="card seq">
      <div className="seq-top">
        <label className="fsearch seq-q">
          <Search className="i" />
          <input value={find} onChange={(e) => setFind(e.target.value)} placeholder="Filter lines" aria-label="Filter lines" spellCheck={false} data-bare />
        </label>
        <div className="seq-ctl">
          {tools}
          {hits.length > 0 && <CopyButton text={hits.map((l) => (l.ts ? `${new Date(l.ts).toISOString()} ${l.text}` : l.text)).join("\n")} />}
        </div>
      </div>
      {shown.length ? (
        <ul className="seq-list ct-lines">
          {shown.map((l) => {
            const lv = l.level && LEVEL[l.level];
            return (
              <li key={l.key} className={`ev ${lv?.cls ?? "lv-vrb"}`}>
                <div className="ev-row ct-live">
                  {l.ts && (
                    <time className="mono" title={time(l.ts)}>
                      {stamp(l.ts)}
                    </time>
                  )}
                  {lv && <span className={`lchip ${lv.cls}`}>{lv.short}</span>}
                  <span className="msg mono">{l.text}</span>
                </div>
              </li>
            );
          })}
        </ul>
      ) : loading ? (
        <div className="bd">
          <Skeleton rows={8} />
        </div>
      ) : (
        <FEmpty icon={<SearchX className="i" />} title={needle ? "No lines match" : "No output"}>
          {needle ? "Clear the filter to see every line." : "The container has not written anything yet."}
        </FEmpty>
      )}
      <div className="pager">
        <span className="muted sm">
          Showing <b>{nf.format(shown.length)}</b> of {nf.format(lines.length)} lines{live ? ", read from the node every 2 s" : ""}
        </span>
        <span className="grow" />
        {foot}
      </div>
    </section>
  );
}

/** Time of day today, with the date on any other day. */
function stamp(ts: number): string {
  const d = new Date(ts);
  const clock = d.toLocaleTimeString([], { hour12: false });
  return d.toDateString() === new Date().toDateString() ? clock : `${d.toLocaleDateString([], { month: "short", day: "2-digit" })} ${clock}`;
}
