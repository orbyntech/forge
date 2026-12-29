// Small pieces shared by the Infrastructure pages (clusters, nodes, networks,
// Docker), in the redesign's class names (src/styles/forge.css).
import { Link } from "@tanstack/react-router";
import { Container, Server } from "lucide-react";

import type { MetricSample } from "../../api/hooks";
import { nodeFacts, nodeName, type ClusterMode, type Server as Node } from "../../api/types";
import { shortId } from "../../lib/shortId";

/** Native (Forge scheduler) or Swarm, as a chip. */
export function ModeBadge({ mode }: { mode?: ClusterMode | null }) {
  return mode === "swarm" ? (
    <span className="badge b-acc" title="Docker Swarm schedules container services">
      <Container className="i" />
      Swarm
    </span>
  ) : (
    <span className="badge b-teal" title="Forge schedules services through its agents">
      <Server className="i" />
      Native
    </span>
  );
}

/** Who places services on a cluster of this mode. */
export const schedulerOf = (mode?: ClusterMode | null) => (mode === "swarm" ? "Docker Swarm scheduler" : "Forge scheduler");

/** A usage meter (`.meter`): amber over 70 %, red over 85 %; `—` when unknown. */
export function Usage({ value, title }: { value?: number | null; title?: string }) {
  if (value === undefined || value === null || !Number.isFinite(value)) return <span className="faint">—</span>;
  const v = Math.max(0, Math.min(100, value));
  return (
    <div className="meter" title={title}>
      <div className={`bar ${v > 85 ? "b" : v > 70 ? "w" : ""}`}>
        <i style={{ width: `${v}%` }} />
      </div>
      <span>{Math.round(v)}%</span>
    </div>
  );
}

/** CPU, memory and disk use of a node's latest sample, in percent. */
export function usageOf(m?: Partial<MetricSample> | null) {
  const pct = (a?: number, b?: number) => (typeof a === "number" && typeof b === "number" && b > 0 ? (a / b) * 100 : undefined);
  return {
    cpu: typeof m?.cpu === "number" && Number.isFinite(m.cpu) ? m.cpu : undefined,
    mem: pct(m?.mem_used, m?.mem_total),
    disk: pct(m?.disk_used, m?.disk_total),
  };
}

/** CPU, RAM and disk totals: facts first, the latest sample as fallback; `undefined` parts when unknown. */
export function nodeSpecs(n: Node, m?: Partial<MetricSample> | null) {
  const f = nodeFacts(n);
  const pos = (v: unknown) => (typeof v === "number" && Number.isFinite(v) && v > 0 ? v : undefined);
  return { cpus: f.cpus ?? pos(m?.cpus), mem: f.mem_total_bytes ?? pos(m?.mem_total), disk: f.disk_total_bytes ?? pos(m?.disk_total) };
}

/** The OS line of a node: facts' version first; `—` when unknown. */
export function nodeOs(n: Node): string {
  const f = nodeFacts(n);
  return f.os_version ?? f.os ?? (n.os?.trim() || "—");
}

/** `linux`, `windows` or the raw OS name, lower case. */
export const osFamily = (os: string | null | undefined) => ((os ?? "").toLowerCase().startsWith("win") ? "windows" : (os ?? "").toLowerCase() || "unknown");

/** Status word for a node: drained shows as `draining`, pending as `pending`. */
export const nodeState = (n: Node) => (n.status === "online" && n.drained ? "draining" : n.status);

/** A node's name as a link to it (truncated with a tooltip). */
export function NodeLink({ node, id, label, className = "nm" }: { node?: Pick<Node, "id" | "hostname" | "display_name"> | null; id?: string; label?: string; className?: string }) {
  const nid = node?.id ?? id ?? "";
  const name = label ?? (node ? nodeName(node) : shortId(nid) || "—");
  if (!nid) return <span className="faint">—</span>;
  return (
    <Link to="/nodes/$nodeId" params={{ nodeId: nid }} className={`${className} trunc`} title={name}>
      {name}
    </Link>
  );
}

/** Latency in ms with a tone (amber over 20 ms, red over 100 ms); `—` when unknown. */
export function Latency({ ms }: { ms?: number | null }) {
  if (ms === undefined || ms === null || !Number.isFinite(ms)) return <span className="faint">—</span>;
  const tone = ms > 100 ? "t-bad" : ms > 20 ? "t-warn" : "";
  return <span className={`mono ${tone}`}>{ms < 10 ? ms.toFixed(1) : Math.round(ms)} ms</span>;
}

/** A network chip (`.netchip`) for a CIDR or name; colour derived from the text so a network keeps its colour everywhere. */
export function NetChip({ label, title }: { label: string; title?: string }) {
  const hues = ["var(--color-accent)", "var(--color-teal)", "var(--color-violet)", "var(--color-ok)", "var(--color-warn)"];
  let h = 0;
  for (const ch of label) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return (
    <span className="netchip" style={{ ["--c" as string]: hues[h % hues.length] }} title={title ?? label}>
      {label}
    </span>
  );
}

/** An environment's name as a link to its page (or to Projects when it has no project). */
export function EnvLink({ env, className = "" }: { env: { id: string; name: string; project_id: string | null }; className?: string }) {
  return env.project_id ? (
    <Link to="/projects/$projectId/env/$envId" params={{ projectId: env.project_id, envId: env.id }} className={`${className} trunc`} title={env.name}>
      {env.name}
    </Link>
  ) : (
    <Link to="/projects" search={{ sel: `env:${env.id}` }} className={`${className} trunc`} title={env.name}>
      {env.name}
    </Link>
  );
}
