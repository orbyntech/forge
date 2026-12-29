// Formatters for times, durations, sizes and rates. `components/ui.tsx` and
// `components/Traffic.tsx` re-export them.

import { shortId } from "./shortId";

export const time = (ms: number | null | undefined) => (ms ? new Date(ms).toLocaleString() : "—");

export function ago(ms: number | null | undefined): string {
  if (!ms) return "never";
  const s = Math.round((Date.now() - ms) / 1000);
  if (s < 0) return `in ${fmtSpan(-s)}`;
  if (s < 10) return "just now";
  return `${fmtSpan(s)} ago`;
}

function fmtSpan(s: number) {
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86400)}d`;
}

/**
 * A compact event time for dense feeds: `HH:MM:SS.mmm` today, with the date
 * before it on other days. Pair it with `time()` in a tooltip.
 */
export function stamp(ms: number | null | undefined): string {
  if (!ms) return "—";
  const d = new Date(ms);
  const pad = (n: number, w = 2) => String(n).padStart(w, "0");
  const today = new Date().toDateString() === d.toDateString();
  const t = `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
  return today ? t : `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${t}`;
}

/** `shortId`, or `—` without an id. */
export const short = (id: string | null | undefined) => (id ? shortId(id) : "—");

/** Elapsed time: 840ms, 4.2s, 3m 12s, 2h 05m; `—` when unknown or negative. */
export function duration(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return "—";
  if (ms < 1000) return `${Math.round(ms)}ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(s < 10 ? 1 : 0)}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${Math.floor(s % 60)}s`;
  return `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, "0")}m`;
}

/** Binary size: 812 B, 12.4 KiB, 3.1 MiB, 1.2 GiB; `—` when unknown. */
export function bytes(n: number | null | undefined): string {
  if (n === null || n === undefined || !Number.isFinite(n) || n < 0) return "—";
  if (n < 1024) return `${n} B`;
  const units = ["KiB", "MiB", "GiB", "TiB", "PiB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}

/** Epoch ms or an ISO date string as epoch ms (undefined when unparseable). */
export function toMs(v: number | string | null | undefined): number | undefined {
  if (typeof v === "number") return v || undefined;
  if (!v) return undefined;
  const t = Date.parse(v);
  return Number.isNaN(t) ? undefined : t;
}

/** Bytes per second: 812 B/s, 12.4 KB/s, 3.1 MB/s, 1.2 GB/s. */
export function bytesRate(bps: number): string {
  if (!bps || bps < 1) return "0 B/s";
  if (bps < 1024) return `${Math.round(bps)} B/s`;
  const kb = bps / 1024;
  if (kb < 1024) return `${kb.toFixed(kb < 10 ? 1 : 0)} KB/s`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(mb < 10 ? 1 : 0)} MB/s`;
  return `${(mb / 1024).toFixed(1)} GB/s`;
}

/** Uptime from seconds: `3d 4h`, `4h 12m`, `12m`. */
export function uptime(s: number) {
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
}

/** State names whose readable label is not just the words of the value. */
const STATE_LABELS: Record<string, string> = {
  awaiting_approval: "awaiting approval",
  rolled_back: "rolled back",
  not_deployed: "not deployed",
  "not-deployed": "not deployed",
  "node-offline": "node offline",
};

/**
 * A state or status value as people read it, in the lowercase the chips use:
 * `awaiting_approval` → `awaiting approval`. One map for every state chip
 * (deployments, jobs, stacks); unknown values get their underscores as spaces.
 */
export function stateLabel(value: string | null | undefined): string {
  const v = String(value ?? "").trim();
  if (!v) return "unknown";
  return STATE_LABELS[v] ?? v.replace(/_+/g, " ");
}

/**
 * Time since `startedAt` (epoch ms) as `up 4h 12m`, computed when shown so it
 * stays right; null when the start is unknown or in the future.
 */
export function upFor(startedAt: number | null | undefined, now = Date.now()): string | null {
  if (!startedAt || !Number.isFinite(startedAt) || startedAt > now + 60_000) return null;
  const s = Math.max(0, Math.floor((now - startedAt) / 1000));
  return s < 60 ? `up ${s}s` : `up ${uptime(s)}`;
}

/** The server's words as a sentence of its own: a capital, a full stop, and quotes for `code`. */
export function sentence(text: string): string {
  const t = text.replace(/`/g, '"').trim();
  return t && `${t.charAt(0).toUpperCase()}${t.slice(1)}${/[.!?]$/.test(t) ? "" : "."}`;
}
