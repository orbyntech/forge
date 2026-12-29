// Logs (design/plans/mockups/logs.html): Seq-style search across every
// service's events. `Text` or `Property="value"` (Enter runs it), level pills
// with counts, a histogram stacked by level (click a bar to zoom), rows with
// a level stripe and highlighted property values, expanded rows with the
// exception, the properties and "= filter", and a live tail. The filter lives
// in the URL.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { CircleOff, KeyRound, Loader2, Search, SearchX, X } from "lucide-react";
import { Fragment, useMemo, useState } from "react";

import { analyticsUnavailable, analyticsWorkerMissing } from "../api/analytics";
import { useEnvPaths } from "../api/envPaths";
import { useServices, useServers } from "../api/hooks";
import { LOG_LEVELS, type LogFilter, parseLevels, parseList, useLogEvents, useLogHistogram, useLogTail } from "../api/logs";
import { useCrumbs } from "../app/crumbs";
import { type TreeSelection, TreeMultiSelect } from "../components/TreeMultiSelect";
import { StackedHistogram } from "../components/charts/StackedHistogram";
import { EventRow, type RowContext } from "../components/logs/EventRow";
import { LevelFilter } from "../components/logs/LevelFilter";
import { LEVEL } from "../components/logs/levels";
import { LogSignals } from "../components/logs/LogSignals";
import { SourcePop, SourceTokens } from "../components/logs/SourceFilter";
import { serviceTree } from "../components/logs/serviceTree";
import { ErrorNote, Skeleton } from "../components/ui";
import { FEmpty, PageHead } from "../components/ui/forge";

const nf = new Intl.NumberFormat();

const LEVEL_SERIES = LOG_LEVELS.map((l) => ({ key: l, label: l, bar: LEVEL[l].bar }));

export function Logs() {
  useCrumbs([{ label: "Logs" }]);
  const search = useSearch({ from: "/logs" });
  const navigate = useNavigate();
  const filter: LogFilter = useMemo(() => {
    const services = parseList(search.services);
    const instances = parseList(search.nodes)?.filter((x) => x.includes(":") && !services?.includes(x.split(":")[0]!));
    return {
      services,
      instances: instances?.length ? instances : undefined,
      nodes: parseList(search.node),
      container: search.container,
      stack: search.stack,
      source: search.source,
      levels: parseLevels(search.levels),
      q: search.q,
    };
  }, [search.services, search.nodes, search.node, search.container, search.stack, search.source, search.levels, search.q]);
  const setFilter = (next: LogFilter) =>
    void navigate({
      to: "/logs",
      search: {
        services: next.services?.length ? next.services.join(",") : undefined,
        nodes: next.instances?.length ? next.instances.join(",") : undefined,
        node: next.nodes?.length ? next.nodes.join(",") : undefined,
        container: next.container || undefined,
        stack: next.stack || undefined,
        source: next.source,
        levels: next.levels?.length ? next.levels.join(",") : undefined,
        q: next.q?.trim() || undefined,
      },
      replace: true,
    });

  const [live, setLive] = useState(false);
  const apps = useServices();
  const servers = useServers();
  const envPaths = useEnvPaths();
  const groups = useMemo(() => serviceTree(apps.data, servers.data, envPaths.of), [apps.data, servers.data, envPaths.of]);
  const events = useLogEvents(filter);
  const histogram = useLogHistogram(filter, live);
  const tail = useLogTail(filter, live && events.isSuccess);

  const off = analyticsUnavailable(events.error) ?? analyticsUnavailable(histogram.error);
  const workerMissing = analyticsWorkerMissing(events.error) || analyticsWorkerMissing(histogram.error);
  const pages = events.data?.pages ?? [];
  const rows = pages.flatMap((p) => p.events.map((e) => ({ e, fresh: !!p.arrived })));
  const onlyService = filter.services?.length === 1 && !filter.instances?.length ? filter.services[0] : undefined;
  const onlyInstance = !filter.services?.length && filter.instances?.length === 1 ? filter.instances[0]?.split(":") : undefined;
  const ctx: RowContext = {
    service: onlyService ?? onlyInstance?.[0],
    node: filter.nodes?.length === 1 ? filter.nodes[0] : onlyInstance?.[1],
    showSource: !filter.source && new Set(rows.map((r) => r.e.source)).size > 1,
  };
  const filtered = !!(filter.q || filter.levels || filter.services || filter.instances || filter.nodes || filter.container || filter.stack || filter.source);
  const liveWhy = off ? "Analytics is not available" : !events.isSuccess ? "Waiting for the first page" : undefined;

  const appendToken = (t: string) => setFilter({ ...filter, q: [filter.q?.trim(), t].filter(Boolean).join(" ") });
  const run = (q: string) => {
    // Run is a one-off load, so it ends live mode. A changed query applies
    // through the URL; the same query reloads.
    setLive(false);
    if ((q.trim() || undefined) !== (filter.q?.trim() || undefined)) setFilter({ ...filter, q });
    else {
      void events.refetch();
      void histogram.refetch();
    }
  };

  return (
    <>
      <PageHead
        title="Logs"
        sub="Structured events from every service: CLEF/Seq ingest, container output, journald, log files, syslog and GELF."
        info={
          <>
            <p>
              Type text, or a property query like <code>StatusCode="503"</code>, and press Enter.
            </p>
            <p>
              Click a level to filter, a histogram bar to zoom into that slice, or <b>= filter</b> on any property of an event. <b>Live</b> keeps loading new events.
            </p>
          </>
        }
      />
      <LogSignals filter={filter} onApply={(f) => setFilter(f)} />
      {off ? (
        <div className="card">
          <FEmpty icon={<CircleOff className="i" />} title="Log analytics is not available" action={<Link className="btn sm" to="/settings">Open Settings</Link>}>
            {off} Logs are stored in the analytics database.{" "}
            {workerMissing ? "Install the worker on the Forge server, or point forge.toml at it, then logs work without a restart." : "Turn analytics on in Settings to collect and search application events."}
          </FEmpty>
        </div>
      ) : (
        <section className="card seq">
          <div className="seq-top">
            <SeqQuery key={filter.q ?? ""} value={filter.q ?? ""} loading={events.isFetching} onRun={run} />
            <div className="seq-ctl">
              <div className="treeslot">
                <TreeMultiSelect
                  label="Service"
                  noun="services"
                  placeholder="All services"
                  searchPlaceholder="Search projects, environments, services, nodes…"
                  groups={groups}
                  value={toSelection(filter)}
                  onChange={(sel) =>
                    setFilter({
                      ...filter,
                      services: sel.groups.length ? sel.groups : undefined,
                      instances: sel.leaves.length ? sel.leaves.map((l) => `${l.group}:${l.leaf}`) : undefined,
                    })
                  }
                />
              </div>
              <SourcePop filter={filter} onChange={setFilter} servers={servers.data} seen={rows.map((r) => r.e)} />
              <button type="button" className={`fbtn live ${live ? "on" : ""}`} aria-pressed={live} disabled={!!liveWhy && !live} title={liveWhy ?? (live ? "Stop following new events" : "Follow new events as they arrive")} onClick={() => setLive(!live)}>
                <span className="ldot" />
                <span>Live</span>
              </button>
            </div>
          </div>
          <LevelFilter filter={filter} onChange={setFilter} histogram={histogram.data} />
          <div className="seq-hist">
            <StackedHistogram
              storageKey="forge.logs.chart"
              series={LEVEL_SERIES}
              buckets={histogram.data?.buckets ?? []}
              from={histogram.data?.from}
              to={histogram.data?.to}
              loading={histogram.isPending}
              error={histogram.error && !analyticsUnavailable(histogram.error) ? histogram.error : undefined}
            />
          </div>
          <SourceTokens filter={filter} onChange={setFilter} servers={servers.data} />
          {tail.error && !analyticsUnavailable(tail.error) ? <ErrorNote error={tail.error} /> : null}
          {events.isPending ? (
            <Skeleton rows={10} />
          ) : events.isError ? (
            <div style={{ padding: 12 }}>
              <ErrorNote error={events.error} />
            </div>
          ) : rows.length === 0 ? (
            filtered ? (
              <FEmpty icon={<SearchX className="i" />} title="No events match" action={<button type="button" className="btn sm" onClick={() => setFilter({})}>Clear filters</button>}>
                Nothing in the log matches this filter. Widen the levels or remove search terms.
              </FEmpty>
            ) : (
              <FEmpty icon={<KeyRound className="i" />} title="No log events yet" action={<Link className="btn sm" to="/services">Open a service to create an ingest key</Link>}>
                Services send events with a log ingest key (Serilog <code className="mono">WriteTo.Seq</code> or CLEF over HTTP). Container output, journald and files are collected by the nodes.
              </FEmpty>
            )
          ) : (
            <>
              <ul className="seq-list" role="list">
                {rows.map(({ e, fresh }, i) => {
                  const day = dayKey(e.ts);
                  const newDay = i === 0 || dayKey(rows[i - 1]?.e.ts) !== day;
                  return (
                    <Fragment key={e.id}>
                      {newDay && (
                        <li role="presentation" className="seq-day">
                          {dayLabel(e.ts)}
                        </li>
                      )}
                      <EventRow e={e} env={envPaths.of(e.environment_id)} fresh={fresh} ctx={ctx} onToken={appendToken} />
                    </Fragment>
                  );
                })}
              </ul>
              <div className="pager">
                <span className="muted sm">
                  Showing <b>{nf.format(rows.length)}</b> events
                </span>
                <span className="grow" />
                {events.isFetchNextPageError && <span className="sm t-bad">Loading older events failed.</span>}
                {events.hasNextPage ? (
                  <button type="button" className="btn sm" disabled={events.isFetchingNextPage} onClick={() => void events.fetchNextPage()}>
                    {events.isFetchingNextPage && <Loader2 className="i animate-spin" />}
                    Load older events
                  </button>
                ) : (
                  <span className="xs faint">No older events</span>
                )}
              </div>
            </>
          )}
        </section>
      )}
    </>
  );
}

/** The query box: a draft that runs on Enter. Keyed on the applied query, so a URL change resets it. */
function SeqQuery({ value, loading, onRun }: { value: string; loading: boolean; onRun: (q: string) => void }) {
  const [draft, setDraft] = useState(value);
  return (
    <form
      className="fsearch seq-q"
      role="search"
      onSubmit={(ev) => {
        ev.preventDefault();
        onRun(draft);
      }}
    >
      {loading ? <Loader2 className="i animate-spin" /> : <Search className="i" />}
      <input value={draft} onChange={(e) => setDraft(e.target.value)} placeholder='Text, or Property="value"   (Enter to run)' aria-label="Search events" spellCheck={false} data-bare />
      {draft && (
        <button
          type="button"
          className="vbtn"
          aria-label="Clear the search"
          onClick={() => {
            setDraft("");
            onRun("");
          }}
        >
          <X className="i" />
        </button>
      )}
      <span className="kbd">↵</span>
    </form>
  );
}

const toSelection = (f: LogFilter): TreeSelection => ({
  groups: f.services ?? [],
  leaves: (f.instances ?? []).map((x) => {
    const at = x.indexOf(":");
    return { group: x.slice(0, at), leaf: x.slice(at + 1) };
  }),
});

/** The local calendar day of a time, to group rows under a day header. */
const dayKey = (ms: number | null | undefined) => (ms ? new Date(ms).toDateString() : "");

/** "Today", "Yesterday" or the local date, for the day header above its rows. */
function dayLabel(ms: number | null | undefined): string {
  if (!ms) return "Unknown date";
  const d = new Date(ms);
  const today = new Date();
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  if (d.toDateString() === today.toDateString()) return "Today";
  if (d.toDateString() === yesterday.toDateString()) return "Yesterday";
  return d.toLocaleDateString(undefined, { weekday: "short", year: "numeric", month: "short", day: "numeric" });
}
