// Logs (design/plans/mockups/logs.html): Seq-style search across every
// service's events. `Text` or `Property="value"` (Enter runs it), level pills
// with counts, a histogram stacked by level (click a bar to zoom), rows with
// a level stripe and highlighted property values, expanded rows with the
// exception, the properties and "= filter", and a live tail. The filter lives
// in the URL.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { ChevronDown, ChevronRight, CircleOff, KeyRound, Loader2, Search, SearchX, SlidersHorizontal, X } from "lucide-react";
import { Fragment, type ReactNode, useMemo, useState } from "react";

import { analyticsUnavailable, analyticsWorkerMissing } from "../api/analytics";
import { type EnvPath, serviceFullPath, useEnvPaths } from "../api/envPaths";
import { useServices, useServers } from "../api/hooks";
import { LOG_LEVELS, LOG_SOURCES, type LogEvent, type LogFilter, type LogHistogram, type LogLevel, type LogSource, parseLevels, parseList, useLogEvents, useLogHistogram, useLogTail } from "../api/logs";
import { type Service, nodeName, type Server } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { type TreeGroup, type TreeSelection, TreeMultiSelect } from "../components/TreeMultiSelect";
import { StackedHistogram } from "../components/charts/StackedHistogram";
import { LogSignals } from "../components/logs/LogSignals";
import { CopyIcon, ErrorNote, Select, Skeleton, time } from "../components/ui";
import { FEmpty, PageHead, Pop } from "../components/ui/forge";

/** Level styling: the short tag and the mockup class (`lv-inf` …) that colours the stripe, chip and bar. */
const LEVEL: Record<LogLevel, { short: string; cls: string; bar: string }> = {
  Verbose: { short: "VRB", cls: "lv-vrb", bar: "bg-faint/50" },
  Debug: { short: "DBG", cls: "lv-dbg", bar: "bg-faint" },
  Information: { short: "INF", cls: "lv-inf", bar: "bg-accent" },
  Warning: { short: "WRN", cls: "lv-wrn", bar: "bg-warn" },
  Error: { short: "ERR", cls: "lv-err", bar: "bg-bad" },
  Fatal: { short: "FTL", cls: "lv-ftl", bar: "bg-fatal" },
};

const nf = new Intl.NumberFormat();

const LEVEL_SERIES = LOG_LEVELS.map((l) => ({ key: l, label: l, bar: LEVEL[l].bar }));

const show = (v: unknown): string => (v === null || v === undefined ? "null" : typeof v === "string" ? v : JSON.stringify(v));

/** Short tag and tooltip of each event source. */
const SOURCE_TAG: Record<LogSource, string> = { ingest: "app", container: "ctr", journal: "jrnl", file: "file", syslog: "sys", gelf: "gelf" };
const SOURCE_TITLE: Record<LogSource, string> = {
  ingest: "Sent by the service",
  container: "Collected from the container's output",
  journal: "Collected from the native service's journal",
  file: "Read from a log file the service lists",
  syslog: "Received by the node's syslog receiver",
  gelf: "Received by the node's GELF receiver",
};

/** A query token for `name = value`, quoted unless it is a bare word. */
function token(name: string, v: unknown): string {
  const s = show(v);
  return `${name}=${/^[\w.-]+$/.test(s) ? s : `"${s.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`}`;
}

/** Renders the message template with property values highlighted; falls back to the rendered message. */
function Message({ e }: { e: LogEvent }) {
  const tpl = e.message_template;
  if (!tpl || !/\{[@$]?[\w.]+(?:[,:][^}]*)?\}/.test(tpl)) return <>{e.message || "—"}</>;
  const out: ReactNode[] = [];
  const re = /\{\{|\}\}|\{([@$]?)([\w.]+)(?:[,:][^}]*)?\}/g;
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(tpl))) {
    if (m.index > last) out.push(tpl.slice(last, m.index));
    const name = m[2];
    if (m[0] === "{{" || m[0] === "}}") out.push(m[0].charAt(0));
    else if (name !== undefined && e.properties && name in e.properties) {
      out.push(
        <span key={m.index} className="prop" title={name}>
          {show(e.properties[name])}
        </span>,
      );
    } else out.push(m[0]);
    last = re.lastIndex;
  }
  out.push(tpl.slice(last));
  return <>{out}</>;
}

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
          <Levels filter={filter} onChange={setFilter} histogram={histogram.data} />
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
                      <Row e={e} env={envPaths.of(e.environment_id)} fresh={fresh} ctx={ctx} onToken={appendToken} />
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
      <input value={draft} onChange={(e) => setDraft(e.target.value)} placeholder='Text, or Property="value"   (Enter to run)' aria-label="Search events" spellCheck={false} />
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

/**
 * Project → environment → service → the nodes it runs on (one entry per
 * node; active before standby). Services of an unknown environment sit
 * under an "Other" header so they stay selectable.
 */
function serviceTree(apps: Service[] | undefined, servers: Server[] | undefined, envOf: (id: string | null | undefined) => EnvPath | undefined): TreeGroup[] {
  const names = new Map((Array.isArray(servers) ? servers : []).map((s) => [s.id, nodeName(s)]));
  const NONE = "\uffff"; // sorts unknown projects and environments last
  return (Array.isArray(apps) ? apps : [])
    .map((a) => {
      const seen = new Set<string>();
      const children = (Array.isArray(a.instances) ? a.instances : [])
        .filter((i) => i?.server_id && !seen.has(i.server_id) && seen.add(i.server_id))
        .sort((x, y) => (x.role === y.role ? 0 : x.role === "active" ? -1 : 1))
        .map((i) => ({ id: i.server_id, label: names.get(i.server_id) ?? i.server_id.slice(0, 8), badge: i.role === "standby" ? "standby" : undefined }));
      const env = envOf(a.environment_id);
      const label = a.name || a.id.slice(0, 8);
      const path = [
        { id: env?.projectId ? `p:${env.projectId}` : "p:", label: env?.project ?? "Other" },
        { id: `e:${a.environment_id || "none"}`, label: env?.environment ?? (a.environment_id ? a.environment_id.slice(0, 8) : "No environment") },
      ];
      return { id: a.id, label, title: serviceFullPath(label, env), path, children, sort: [env?.project ?? NONE, env?.environment ?? NONE, label] };
    })
    .sort((x, y) => x.sort[0]!.localeCompare(y.sort[0]!) || x.path[0]!.id.localeCompare(y.path[0]!.id) || x.sort[1]!.localeCompare(y.sort[1]!) || x.path[1]!.id.localeCompare(y.path[1]!.id) || x.sort[2]!.localeCompare(y.sort[2]!))
    .map(({ sort: _sort, ...g }) => g);
}

const toSelection = (f: LogFilter): TreeSelection => ({
  groups: f.services ?? [],
  leaves: (f.instances ?? []).map((x) => {
    const at = x.indexOf(":");
    return { group: x.slice(0, at), leaf: x.slice(at + 1) };
  }),
});

/**
 * A container name without what the row already says: the compose stack
 * prefix (`forge-dev-nodes-node-2-1` in stack `forge-dev-nodes` → `node-2`)
 * and the replica suffix. The full name stays in the tooltip and details.
 */
const shortContainer = (e: LogEvent) => {
  let n = e.container_name ?? "—";
  if (e.stack && n.startsWith(`${e.stack}-`) && n.length > e.stack.length + 1) n = n.slice(e.stack.length + 1);
  return n.replace(/-\d+$/, "") || n;
};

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

/** The time of day only; the day header above the row carries the date. */
function clock(ms: number | null | undefined): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number, w = 2) => String(n).padStart(w, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}


function Levels({ filter, onChange, histogram }: { filter: LogFilter; onChange: (f: LogFilter) => void; histogram?: LogHistogram }) {
  const counts = useMemo(() => {
    const c: Partial<Record<LogLevel, number>> = {};
    for (const b of histogram?.buckets ?? []) for (const l of LOG_LEVELS) c[l] = (c[l] ?? 0) + (b.counts?.[l] ?? 0);
    return c;
  }, [histogram]);
  const on = new Set(filter.levels ?? []);
  const toggle = (l: LogLevel) => {
    const next = new Set(on);
    if (next.has(l)) next.delete(l);
    else next.add(l);
    onChange({ ...filter, levels: LOG_LEVELS.filter((x) => next.has(x)) });
  };
  return (
    <div className="seq-lv" role="group" aria-label="Levels">
      <span className="faint xs">Level</span>
      <div className="lvseg">
        {LOG_LEVELS.map((l) => {
          const n = histogram ? counts[l] : undefined;
          return (
            <button key={l} type="button" className={on.has(l) ? "on" : ""} aria-pressed={on.has(l)} onClick={() => toggle(l)} title={`${on.has(l) ? "Hide" : "Show only"} ${l}${n !== undefined ? ` (${nf.format(n)} in the window)` : ""}`}>
              <span className={`ldot ${LEVEL[l].cls}`} />
              <span className="lname">{l}</span>
              <span className="lshort">{LEVEL[l].short}</span>
              <span className="c">{n === undefined ? "—" : nf.format(n)}</span>
            </button>
          );
        })}
      </div>
      {on.size > 0 && (
        <button type="button" className="linkbtn" onClick={() => onChange({ ...filter, levels: undefined })}>
          All levels
        </button>
      )}
    </div>
  );
}

/** "project/environment/service on node" or "container on node", for the row tooltip. */
const origin = (e: LogEvent, env: EnvPath | undefined) => [e.service ? serviceFullPath(e.service, env) : (e.container_name ?? "—"), e.service && e.container_name ? `(${e.container_name})` : "", e.node ? `on ${e.node}` : "", e.stream ?? ""].filter(Boolean).join(" ");

const SOURCE_LABEL: Record<LogSource, string> = { ingest: "Sent by services (CLEF/Seq)", container: "Container output", journal: "Native service journal", file: "Log files", syslog: "Syslog", gelf: "GELF" };

/** Source, node, container and stack in one popover; options for container and stack come from the events loaded. */
function SourcePop({ filter, onChange, servers, seen }: { filter: LogFilter; onChange: (f: LogFilter) => void; servers: Server[] | undefined; seen: LogEvent[] }) {
  const uniq = (xs: (string | null | undefined)[], cur?: string) => [...new Set([...xs, cur ?? null].filter((x): x is string => !!x))].sort();
  const n = (filter.source ? 1 : 0) + (filter.nodes?.length ?? 0) + (filter.container ? 1 : 0) + (filter.stack ? 1 : 0);
  return (
    <Pop
      width={300}
      trigger={
        <button type="button" className="fbtn">
          <SlidersHorizontal className="i" />
          <span>Source & node</span>
          {n > 0 && <b className="fcount">{n}</b>}
        </button>
      }
    >
      <div className="pop-h">
        <b>Source & node</b>
      </div>
      <div className="pop-b col" style={{ gap: 8, padding: 12 }}>
        <label className="field">
          <span className="xs faint">Source</span>
          <Select value={filter.source ?? ""} onChange={(e) => onChange({ ...filter, source: LOG_SOURCES.find((s) => s === e.target.value) })}>
            <option value="">Every source</option>
            {LOG_SOURCES.map((s) => (
              <option key={s} value={s}>
                {SOURCE_LABEL[s]}
              </option>
            ))}
          </Select>
        </label>
        <label className="field">
          <span className="xs faint">Node</span>
          <Select value={filter.nodes?.[0] ?? ""} onChange={(e) => onChange({ ...filter, nodes: e.target.value ? [e.target.value] : undefined })}>
            <option value="">Every node</option>
            {(Array.isArray(servers) ? servers : []).map((s) => (
              <option key={s.id} value={s.id}>
                {nodeName(s)}
              </option>
            ))}
          </Select>
        </label>
        <label className="field">
          <span className="xs faint">Container</span>
          <Select value={filter.container ?? ""} onChange={(e) => onChange({ ...filter, container: e.target.value || undefined })}>
            <option value="">Any container</option>
            {uniq(seen.map((e) => e.container_name), filter.container).map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </Select>
        </label>
        <label className="field">
          <span className="xs faint">Stack</span>
          <Select value={filter.stack ?? ""} onChange={(e) => onChange({ ...filter, stack: e.target.value || undefined })}>
            <option value="">Any stack</option>
            {uniq(seen.map((e) => e.stack), filter.stack).map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </Select>
        </label>
      </div>
    </Pop>
  );
}

/** The active source, node, container and stack filters as removable tokens. */
function SourceTokens({ filter, onChange, servers }: { filter: LogFilter; onChange: (f: LogFilter) => void; servers: Server[] | undefined }) {
  const name = (id: string) => {
    const s = (Array.isArray(servers) ? servers : []).find((x) => x.id === id);
    return s ? nodeName(s) : id.slice(0, 8);
  };
  const toks: { k: string; label: string; value: string; clear: () => void }[] = [
    ...(filter.source ? [{ k: "src", label: "Source", value: SOURCE_LABEL[filter.source], clear: () => onChange({ ...filter, source: undefined }) }] : []),
    ...(filter.nodes ?? []).map((id) => ({ k: `n:${id}`, label: "Node", value: `@${name(id)}`, clear: () => onChange({ ...filter, nodes: (filter.nodes ?? []).filter((x) => x !== id) }) })),
    ...(filter.container ? [{ k: "ctr", label: "Container", value: filter.container, clear: () => onChange({ ...filter, container: undefined }) }] : []),
    ...(filter.stack ? [{ k: "stk", label: "Stack", value: filter.stack, clear: () => onChange({ ...filter, stack: undefined }) }] : []),
  ];
  if (!toks.length) return null;
  return (
    <div className="tokens">
      {toks.map((t) => (
        <span key={t.k} className="tok">
          <span className="faint">{t.label}</span> {t.value}
          <button type="button" aria-label={`Remove ${t.label} filter`} onClick={t.clear}>
            <X className="i" />
          </button>
        </span>
      ))}
      <button type="button" className="linkbtn" onClick={() => onChange({ ...filter, source: undefined, nodes: undefined, container: undefined, stack: undefined })}>
        Clear
      </button>
    </div>
  );
}


/** What the filter already fixes, so rows don't repeat it on every line. */
interface RowContext {
  /** Every row comes from this one service. */
  service?: string;
  /** Every row comes from this one node. */
  node?: string;
  /** Show the source tag: rows come from more than one source. */
  showSource: boolean;
}

/** One event: time, level chip, message, then where it came from (without what the filter fixes). */
function Row({ e, env, fresh, ctx, onToken }: { e: LogEvent; env: EnvPath | undefined; fresh: boolean; ctx: RowContext; onToken: (t: string) => void }) {
  const [open, setOpen] = useState(false);
  const lv = LEVEL[e.level] ?? LEVEL.Information;
  const showService = !(ctx.service && e.service_id === ctx.service);
  const showNode = !!e.node && !(ctx.node && e.server_id === ctx.node);
  return (
    <li className={`ev ${lv.cls} ${e.level === "Fatal" ? "fatal" : ""} ${fresh ? "fresh" : ""}`}>
      <button type="button" className="ev-row" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? <ChevronDown className="faint" /> : <ChevronRight className="faint" />}
        <time className="mono" title={time(e.ts)} dateTime={new Date(e.ts || 0).toISOString()}>
          {clock(e.ts)}
        </time>
        <span className={`lchip ${lv.cls}`} title={e.level}>
          {lv.short}
        </span>
        <span className="msg">
          <Message e={e} />
        </span>
        <span className="origin" title={origin(e, env)}>
          {showService && (e.service ? <span className="otag">{e.service}</span> : <span className="mono">{shortContainer(e)}</span>)}
          {showService && e.service && e.container_name && <span className="mono">{shortContainer(e)}</span>}
          {showNode && <span className="mono">@{e.node}</span>}
          {e.stream === "stderr" && <span className="mono t-bad">stderr</span>}
          {e.exception && <span className="t-bad">exception</span>}
          {ctx.showSource && (
            <span className="src" title={SOURCE_TITLE[e.source]}>
              {SOURCE_TAG[e.source] ?? e.source}
            </span>
          )}
        </span>
      </button>
      {open && <Detail e={e} env={env} onToken={onToken} />}
    </li>
  );
}

function Detail({ e, env, onToken }: { e: LogEvent; env: EnvPath | undefined; onToken: (t: string) => void }) {
  const props = Object.entries(e.properties ?? {});
  return (
    <div className="ev-d">
      <p className="select-text">{e.message || "—"}</p>
      {e.exception && (
        <div style={{ position: "relative" }}>
          <pre className="exc select-text">{e.exception}</pre>
          <span style={{ position: "absolute", top: 6, right: 6 }}>
            <CopyIcon text={e.exception} label="Copy exception" />
          </span>
        </div>
      )}
      <div className="pgrid">
        <div className="pk">Time</div>
        <div className="pv">{time(e.ts)}</div>
        <div className="pk">Service</div>
        <div className="pv">
          {e.service_id ? (
            <Link to="/services/$serviceId" params={{ serviceId: e.service_id }}>
              {e.service || e.service_id.slice(0, 8)}
            </Link>
          ) : (
            "—"
          )}
        </div>
        {e.service_id && env?.projectId && (
          <>
            <div className="pk">Environment</div>
            <div className="pv">
              {e.environment_id ? (
                <Link to="/projects/$projectId/env/$envId" params={{ projectId: env.projectId, envId: e.environment_id }}>
                  {env.path}
                </Link>
              ) : (
                (env.path ?? "—")
              )}
            </div>
          </>
        )}
        <div className="pk">Node</div>
        <div className="pv">
          {e.server_id ? (
            <Link to="/nodes/$nodeId" params={{ nodeId: e.server_id }}>
              {e.node || e.server_id.slice(0, 8)}
            </Link>
          ) : (
            (e.node ?? "—")
          )}
        </div>
        <div className="pk">Source</div>
        <div className="pv">{e.source === "container" ? `container${e.stream ? ` · ${e.stream}` : ""}` : e.source}</div>
        {e.container_name && (
          <>
            <div className="pk">Container</div>
            <div className="pv">
              {e.server_id ? (
                <Link className="mono" to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: e.server_id, containerId: e.container_name }}>
                  {e.container_name}
                </Link>
              ) : (
                <span className="mono">{e.container_name}</span>
              )}
            </div>
          </>
        )}
        {e.stack && (
          <>
            <div className="pk">Stack</div>
            <div className="pv">{e.stack}</div>
          </>
        )}
        {e.event_type && (
          <>
            <div className="pk">Event type</div>
            <div className="pv mono">{e.event_type}</div>
          </>
        )}
        <div className="pk">Trace</div>
        <div className="pv mono">{e.trace_id ?? "—"}{e.trace_id && <CopyIcon text={e.trace_id} label="Copy trace id" />}</div>
        {e.span_id && (
          <>
            <div className="pk">Span</div>
            <div className="pv mono">{e.span_id}</div>
          </>
        )}
        <div className="pk">Ingested</div>
        <div className="pv">{time(e.ingest_ts)}</div>
        {props.map(([k, v]) => (
          <Fragment key={k}>
            <div className="pk" title={k}>
              {k}
            </div>
            <div className="pv">
              <span className="mono select-text">{show(v)}</span>{" "}
              <button type="button" className="linkbtn xs" title={`Add ${token(k, v)} to the search`} onClick={() => onToken(token(k, v))}>
                = filter
              </button>
            </div>
          </Fragment>
        ))}
      </div>
    </div>
  );
}
