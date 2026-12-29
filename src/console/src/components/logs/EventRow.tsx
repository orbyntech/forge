// One event of the log: its row, and what the row shows when it is opened.
import { Link } from "@tanstack/react-router";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Fragment, type ReactNode, useState } from "react";

import { type EnvPath, serviceFullPath } from "../../api/envPaths";
import type { LogEvent, LogSource } from "../../api/logs";
import { shortId } from "../../lib/shortId";
import { CopyIcon, time } from "../ui";
import { LEVEL } from "./levels";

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
export function EventRow({ e, env, fresh, ctx, onToken }: { e: LogEvent; env: EnvPath | undefined; fresh: boolean; ctx: RowContext; onToken: (t: string) => void }) {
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
              {e.service || shortId(e.service_id)}
            </Link>
          ) : (
            "—"
          )}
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
