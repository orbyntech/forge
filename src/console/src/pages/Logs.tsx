// Logs (design/plans/mockups/logs.html): Seq-style search across every
// service's events: a time range, then words or conditions (D-345), level pills
// with counts, a histogram stacked by level (click a bar to zoom), rows with
// a level stripe and highlighted property values, expanded rows with the
// exception, the properties and "= filter", and a live tail. The filter lives
// in the URL.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { CircleOff, KeyRound, Loader2, RotateCcw, SearchX } from "lucide-react";
import { Fragment, useMemo, useState } from "react";

import { analyticsUnavailable, analyticsWorkerMissing } from "../api/analytics";
import { useEnvPaths } from "../api/envPaths";
import { useServices, useServers } from "../api/hooks";
import { LOG_LEVELS, LOG_RANGES, LOG_SOURCES, type LogEvent, type LogFilter, parseLevels, parseList, useLogEvents, useLogHistogram, useLogTail } from "../api/logs";
import { nodeName } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText } from "../app/toast";
import { type TreeSelection, TreeMultiSelect } from "../components/TreeMultiSelect";
import { StackedHistogram } from "../components/charts/StackedHistogram";
import { useUnzoomed } from "../components/charts/useUnzoomed";
import { TimeRange } from "../components/filters/TimeRange";
import { EventRow, type RowContext, type RowTools } from "../components/logs/EventRow";
import { EventsAround } from "../components/logs/EventsAround";
import { ExportMenu } from "../components/logs/ExportMenu";
import { LevelFilter } from "../components/logs/LevelFilter";
import { LEVEL } from "../components/logs/levels";
import { LogSignals } from "../components/logs/LogSignals";
import { SearchEditor } from "../components/logs/SearchEditor";
import { SourcePop, SourceTokens } from "../components/logs/SourceFilter";
import { serviceTree } from "../components/logs/serviceTree";
import { ErrorNote, Skeleton } from "../components/ui";
import { FEmpty, PageHead } from "../components/ui/forge";
import { addCondition, asPhrase, searchError, tokenize } from "../lib/logQuery";

const nf = new Intl.NumberFormat();

const RANGE_PRESETS = LOG_RANGES.map((key) => ({ key, label: key.replace(/(\d+)/, "$1 ") }));
const hasCondition = (q: string) => tokenize(q).some((t) => t.kind === "op" || t.kind === "keyword");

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
      range: search.range,
      from: search.range ? undefined : search.from,
      to: search.range ? undefined : search.to,
    };
  }, [search.services, search.nodes, search.node, search.container, search.stack, search.source, search.levels, search.q, search.range, search.from, search.to]);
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
        range: next.range,
        from: next.range ? undefined : next.from,
        to: next.range ? undefined : next.to,
      },
      replace: true,
    });

  const zoom = useUnzoomed<Pick<LogFilter, "range" | "from" | "to">>(!!filter.from && !!filter.to);
  const [around, setAround] = useState<LogEvent>();
  const [wantLive, setLive] = useState(false);
  /** Counts the resets: each gives the search box a fresh start, unsent text included. */
  const [resets, setResets] = useState(0);
  // A window that ended has no new events.
  const live = wantLive && !filter.to;
  const apps = useServices();
  const servers = useServers();
  const { of: envOf } = useEnvPaths();
  const builtinValues = useMemo(() => {
    const names = (list: (string | null | undefined)[]) => [...new Set(list.filter((x): x is string => !!x))].sort();
    const services = Array.isArray(apps.data) ? apps.data : [];
    return {
      level: [...LOG_LEVELS].reverse(),
      source: LOG_SOURCES,
      stream: ["stdout", "stderr"],
      service: names(services.map((a) => a.name)),
      environment: names(services.map((a) => envOf(a.environment_id)?.environment)),
      project: names(services.map((a) => envOf(a.environment_id)?.project)),
      node: names((Array.isArray(servers.data) ? servers.data : []).map(nodeName)),
    };
  }, [apps.data, servers.data, envOf]);
  const groups = useMemo(() => serviceTree(apps.data, servers.data, envOf), [apps.data, servers.data, envOf]);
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
  const liveWhy = off ? "Analytics is not available" : filter.to ? "The time range has an end" : !events.isSuccess ? "Waiting for the first page" : undefined;

  const mistake = events.error ? searchError(errorText(events.error)) : undefined;
  const timed = !!(filter.range || filter.from || filter.to);
  const keepTime = { range: filter.range, from: filter.from, to: filter.to };
  const reset = () => {
    zoom.forget();
    setLive(false);
    setAround(undefined);
    setResets((n) => n + 1);
    setFilter({});
  };

  const add = (condition: string) => setFilter({ ...filter, q: addCondition(filter.q, condition) });
  const tools: RowTools = {
    filter,
    onAdd: (condition) => {
      setAround(undefined);
      add(condition);
    },
    onAround: setAround,
  };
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
              Pick the time range and services first; the search then looks inside them. Type words to find, or conditions such as <code>Status &gt;= 500 AND NOT Path LIKE &apos;/health%&apos;</code>, with <code>AND</code>, <code>OR</code>, <code>NOT</code> and brackets.
            </p>
            <p>
              Suggestions come from recent events. Names with an <code>@</code>, such as <code>@Level</code> or <code>@Service</code>, are the same for every event.
            </p>
            <p>
              Click a level to filter, a bar of the chart to zoom in (or drag over several), or <b>= filter</b> and <b>≠ hide</b> on a value of an event. <b>Live</b> keeps loading new events.
            </p>
          </>
        }
      />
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
            <div className="seq-ctl">
              <TimeRange
                presets={RANGE_PRESETS}
                value={timed ? { range: filter.range, since: filter.from, until: filter.to } : { range: "all" }}
                onChange={(v) => {
                  zoom.forget();
                  setFilter({ ...filter, range: LOG_RANGES.find((r) => r === v.range), from: v.since, to: v.until });
                }}
              />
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
              <button type="button" className="fbtn" title="Clear the time range, services, source, levels and search" onClick={reset}>
                <RotateCcw className="i" aria-hidden />
                <span>Reset</span>
              </button>
              <button type="button" className={`fbtn live ${live ? "on" : ""}`} aria-pressed={live} disabled={!!liveWhy && !live} title={liveWhy ?? (live ? "Stop following new events" : "Follow new events as they arrive")} onClick={() => setLive(!live)}>
                <span className="ldot" />
                <span>Live</span>
              </button>
              <ExportMenu filter={filter} disabled={mistake ? "The search could not be read" : !rows.length ? "No events to export" : undefined} />
            </div>
            <SearchEditor key={resets} value={filter.q ?? ""} filter={filter} builtinValues={builtinValues} loading={events.isFetching} error={mistake} onRun={run} />
            <LogSignals filter={filter} onApply={(f) => setFilter({ ...f, ...keepTime })} />
          </div>
          <div className="seq-hist" hidden={!!mistake}>
            <StackedHistogram
              storageKey="forge.logs.chart"
              series={LEVEL_SERIES}
              buckets={histogram.data?.buckets ?? []}
              from={histogram.data?.from}
              to={histogram.data?.to}
              loading={histogram.isPending}
              error={histogram.error && !mistake && !analyticsUnavailable(histogram.error) ? histogram.error : undefined}
              legend={<LevelFilter filter={filter} onChange={setFilter} histogram={histogram.data} />}
              onPick={(from, to) => {
                zoom.keep(keepTime);
                setFilter({ ...filter, range: undefined, from, to });
              }}
              onReset={
                zoom.unzoomed
                  ? () => {
                      zoom.forget();
                      setFilter({ ...filter, ...zoom.unzoomed });
                    }
                  : undefined
              }
            />
          </div>
          <SourceTokens filter={filter} onChange={setFilter} servers={servers.data} />
          {tail.error && !analyticsUnavailable(tail.error) ? <ErrorNote error={tail.error} /> : null}
          {events.isPending ? (
            <Skeleton rows={10} />
          ) : mistake ? (
            <FEmpty icon={<SearchX className="i" />} title="The search could not be read">
              Correct it above, or search for it as plain text.
            </FEmpty>
          ) : events.isError ? (
            <div style={{ padding: 12 }}>
              <ErrorNote error={events.error} />
            </div>
          ) : rows.length === 0 ? (
            filtered || timed ? (
              <FEmpty
                icon={<SearchX className="i" />}
                title="No events match"
                action={
                  <span className="factions">
                    {timed && (
                      <button type="button" className="btn sm" onClick={() => setFilter({ ...filter, range: undefined, from: undefined, to: undefined })}>
                        Search all time
                      </button>
                    )}
                    {filter.q && hasCondition(filter.q) && (
                      <button type="button" className="btn sm" onClick={() => setFilter({ ...filter, q: asPhrase(filter.q ?? "") })}>
                        Search for it as text
                      </button>
                    )}
                    <button type="button" className="btn sm" onClick={() => setFilter(keepTime)}>
                      Clear filters
                    </button>
                  </span>
                }
              >
                Nothing matches these filters{timed ? " in this time range" : ""}. Property names and values after <code className="mono">=</code> are compared exactly, upper and lower case included; <code className="mono">CONTAINS</code> and <code className="mono">LIKE</code> are not.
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
                      <EventRow e={e} env={envOf(e.environment_id)} fresh={fresh} ctx={ctx} tools={tools} />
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
      {around && <EventsAround key={around.id} e={around} envOf={envOf} tools={tools} onClose={() => setAround(undefined)} />}
    </>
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
