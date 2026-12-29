// One event of the log: its row, and what the row shows when it is opened.
import { Link } from "@tanstack/react-router";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Fragment, type ReactNode, useState } from "react";

import { type EnvPath, serviceFullPath } from "../../api/envPaths";
import type { LogEvent, LogFilter, LogSource } from "../../api/logs";
import { equals } from "../../lib/logQuery";
import { shortId } from "../../lib/shortId";
import { CopyIcon, time } from "../ui";
import { LEVEL } from "./levels";
import { TopValues } from "./TopValues";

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

/** What an opened event can do to the page. */
export interface RowTools {
  /** The filter the event was found with, for counting values. */
  filter: LogFilter;
  /** Adds a condition to the search. */
  onAdd: (condition: string) => void;
  /** Shows what happened before and after an event. */
  onAround: (e: LogEvent) => void;
}

/** "= filter", "≠ hide" and, where counting makes sense, "top values" for one value of the event. */
function Conditions({ name, value, tools, count = true }: { name: string; value: unknown; tools: RowTools; count?: boolean }) {
  const { onAdd, filter } = tools;
  const same = equals(name, value);
  // `NOT` rather than `!=`: hiding a value keeps the events that have none.
  const other = `NOT ${same}`;
  return (
    <span className="ev-cond">
      <button type="button" className="linkbtn xs" title={`Only events like this: ${same}`} onClick={() => onAdd(same)}>
        = filter
      </button>
      <button type="button" className="linkbtn xs" title={`Without events like this: ${other}`} onClick={() => onAdd(other)}>
        ≠ hide
      </button>
      {count && <TopValues name={name} sample={value} filter={filter} onAdd={onAdd} />}
    </span>
  );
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

/** The time of day only; the day header above the row carries the date. */
function clock(ms: number | null | undefined): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number, w = 2) => String(n).padStart(w, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}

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

/** "project/environment/service on node" or "container on node", for the row tooltip. */
const origin = (e: LogEvent, env: EnvPath | undefined) => [e.service ? serviceFullPath(e.service, env) : (e.container_name ?? "—"), e.service && e.container_name ? `(${e.container_name})` : "", e.node ? `on ${e.node}` : "", e.stream ?? ""].filter(Boolean).join(" ");

/** What the filter already fixes, so rows don't repeat it on every line. */
export interface RowContext {
  /** Every row comes from this one service. */
  service?: string;
  /** Every row comes from this one node. */
  node?: string;
  /** Show the source tag: rows come from more than one source. */
  showSource: boolean;
}

/** One event: time, level chip, message, then where it came from (without what the filter fixes). */
export function EventRow({ e, env, fresh, here, ctx, tools }: { e: LogEvent; env: EnvPath | undefined; fresh: boolean; here?: boolean; ctx: RowContext; tools: RowTools }) {
  const [open, setOpen] = useState(false);
  const lv = LEVEL[e.level] ?? LEVEL.Information;
  const showService = !(ctx.service && e.service_id === ctx.service);
  const showNode = !!e.node && !(ctx.node && e.server_id === ctx.node);
  return (
    <li className={`ev ${lv.cls} ${e.level === "Fatal" ? "fatal" : ""} ${fresh ? "fresh" : ""} ${here ? "here" : ""}`} aria-current={here || undefined}>
      <button type="button" className="ev-row" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? <ChevronDown className="faint" /> : <ChevronRight className="faint" />}
        <time className="mono" title={time(e.ts)} dateTime={new Date(e.ts || 0).toISOString()}>
          {clock(e.ts)}
        </time>
        <span className={`lchip ${lv.cls} ${e.level_name ? "own" : ""}`} title={e.level_name ? `${e.level_name} (counts as ${e.level})` : e.level}>
          {e.level_name || lv.short}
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
      {open && <Detail e={e} env={env} here={here} tools={tools} />}
    </li>
  );
}

function Detail({ e, env, here, tools }: { e: LogEvent; env: EnvPath | undefined; here?: boolean; tools: RowTools }) {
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
        <div className="pv">
          {time(e.ts)}
          {!here && (
            <button type="button" className="linkbtn xs ev-around" title="What happened just before and after, without the filter" onClick={() => tools.onAround(e)}>
              events around this one
            </button>
          )}
        </div>
        <div className="pk">Level</div>
        <div className="pv">
          {e.level_name || e.level}
          {e.level_name && <span className="faint"> (counts as {e.level})</span>}
          <Conditions name="@Level" value={e.level_name || e.level} tools={tools} />
        </div>
        <div className="pk">Service</div>
        <div className="pv">
          {e.service_id ? (
            <Link to="/services/$serviceId" params={{ serviceId: e.service_id }}>
              {e.service || shortId(e.service_id)}
            </Link>
          ) : (
            "—"
          )}
          {e.service && <Conditions name="@Service" value={e.service} tools={tools} />}
        </div>
        {e.service_id && env && (
          <>
            <div className="pk">Environment</div>
            <div className="pv">
              {e.environment_id && env.projectId ? (
                <Link to="/projects/$projectId/env/$envId" params={{ projectId: env.projectId, envId: e.environment_id }}>
                  {env.path}
                </Link>
              ) : (
                env.path
              )}
              {env.environment && <Conditions name="@Environment" value={env.environment} tools={tools} />}
            </div>
          </>
        )}
        <div className="pk">Node</div>
        <div className="pv">
          {e.server_id ? (
            <Link to="/nodes/$nodeId" params={{ nodeId: e.server_id }}>
              {e.node || shortId(e.server_id)}
            </Link>
          ) : (
            (e.node ?? "—")
          )}
          {e.node && <Conditions name="@Node" value={e.node} tools={tools} />}
        </div>
        <div className="pk">Source</div>
        <div className="pv">
          {e.source === "container" ? `container${e.stream ? ` · ${e.stream}` : ""}` : e.source}
          <Conditions name="@Source" value={e.source} tools={tools} />
        </div>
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
              <Conditions name="@Container" value={e.container_name} tools={tools} />
            </div>
          </>
        )}
        {e.stack && (
          <>
            <div className="pk">Stack</div>
            <div className="pv">
              {e.stack}
              <Conditions name="@Stack" value={e.stack} tools={tools} />
            </div>
          </>
        )}
        {e.event_type && (
          <>
            <div className="pk">Event type</div>
            <div className="pv">
              <span className="mono">{e.event_type}</span>
              <Conditions name="@EventType" value={e.event_type} count={false} tools={tools} />
            </div>
          </>
        )}
        <div className="pk">Trace</div>
        <div className="pv">
          <span className="mono">{e.trace_id ?? "—"}</span>
          {e.trace_id && <CopyIcon text={e.trace_id} label="Copy trace id" />}
          {e.trace_id && <Conditions name="@TraceId" value={e.trace_id} count={false} tools={tools} />}
        </div>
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
              <span className="mono select-text">{show(v)}</span>
              <Conditions name={k} value={v} tools={tools} />
            </div>
          </Fragment>
        ))}
      </div>
    </div>
  );
}
