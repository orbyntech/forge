// Where events come from: source, node, container and stack, as one popover and as removable tokens.
import { SlidersHorizontal, X } from "lucide-react";

import { LOG_SOURCES, type LogEvent, type LogFilter, type LogSource } from "../../api/logs";
import { type Server, nodeName } from "../../api/types";
import { shortId } from "../../lib/shortId";
import { Select } from "../ui";
import { Pop } from "../ui/forge";

const SOURCE_LABEL: Record<LogSource, string> = { ingest: "Sent by services (CLEF/Seq)", container: "Container output", journal: "Native service journal", file: "Log files", syslog: "Syslog", gelf: "GELF" };

/** Source, node, container and stack in one popover; options for container and stack come from the events loaded. */
export function SourcePop({ filter, onChange, servers, seen }: { filter: LogFilter; onChange: (f: LogFilter) => void; servers: Server[] | undefined; seen: LogEvent[] }) {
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
export function SourceTokens({ filter, onChange, servers }: { filter: LogFilter; onChange: (f: LogFilter) => void; servers: Server[] | undefined }) {
  const name = (id: string) => {
    const s = (Array.isArray(servers) ? servers : []).find((x) => x.id === id);
    return s ? nodeName(s) : shortId(id);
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
