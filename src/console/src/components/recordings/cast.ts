// A recording as a file (asciicast v2) and as something to play (D-337): the
// reader, the two time lines, and what is said about a recording. The file is
// output of a node, so every line of it is checked.
import type { SessionRecording } from "../../api/commandLog";
import { time } from "../../lib/format";

export interface CastSize {
  cols: number;
  rows: number;
}

/** What the screen showed, or its new size, at a time. */
type CastEvent = { at: number; text: string } | { at: number; size: CastSize };

export interface Cast {
  size: CastSize;
  events: CastEvent[];
  /** The last line is not whole: the file ends in the middle of it. */
  endsEarly: boolean;
  /** Lines in the middle that say nothing this console can read. */
  unread: number;
}

/** A size a terminal can have; a file could name one that stops the browser. */
const whole = (v: unknown, least: number, most: number): number | null => (typeof v === "number" && Number.isFinite(v) ? Math.min(Math.max(Math.round(v), least), most) : null);
const sizeOf = (cols: unknown, rows: unknown): CastSize | null => {
  const [c, r] = [whole(cols, 2, 500), whole(rows, 1, 300)];
  return c !== null && r !== null ? { cols: c, rows: r } : null;
};

function parsed(line: string): unknown {
  try {
    return JSON.parse(line);
  } catch {
    return undefined;
  }
}

function eventOf(v: unknown): CastEvent | "other" | null {
  if (!Array.isArray(v)) return null;
  const [seconds, kind, data] = v as unknown[];
  if (typeof seconds !== "number" || !Number.isFinite(seconds) || seconds < 0 || typeof kind !== "string" || typeof data !== "string") return null;
  const at = seconds * 1000;
  if (kind === "o") return { at, text: data };
  if (kind !== "r") return "other";
  const [cols, rows] = data.split("x");
  const size = sizeOf(Number.parseInt(cols ?? "", 10), Number.parseInt(rows ?? "", 10));
  return size && { at, size };
}

/** Reads the file; `null` when it is no asciicast v2 recording. */
export function parseCast(file: string): Cast | null {
  const lines = file.split("\n");
  const head = parsed(lines[0] ?? "");
  const h = (head && typeof head === "object" ? head : {}) as Record<string, unknown>;
  const size = sizeOf(h.width, h.height);
  if (h.version !== 2 || !size) return null;

  const cast: Cast = { size, events: [], endsEarly: false, unread: 0 };
  let last = 0;
  for (let i = 1; i < lines.length; i++) {
    const line = lines[i]!;
    if (!line.trim()) continue;
    const v = parsed(line);
    const e = eventOf(v);
    if (e === "other") continue;
    if (e) {
      // Time does not run back.
      last = e.at = Math.max(last, e.at);
      cast.events.push(e);
    } else if (v === undefined && i === lines.length - 1) cast.endsEarly = true;
    else cast.unread += 1;
  }
  return cast;
}

/** Longest pause when long pauses are skipped, as in `forge sessions replay`. */
const LONGEST_PAUSE = 2_000;

/** When each event is shown, in ms from the start. */
export function timesOf(cast: Cast, skipPauses: boolean): number[] {
  let at = 0;
  let before = 0;
  return cast.events.map((e) => {
    const pause = e.at - before;
    before = e.at;
    at += skipPauses ? Math.min(pause, LONGEST_PAUSE) : pause;
    return at;
  });
}

/** How many events have been shown at `at`. */
export function shownAt(times: readonly number[], at: number): number {
  let low = 0;
  let high = times.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (times[mid]! <= at) low = mid + 1;
    else high = mid;
  }
  return low;
}

/** The same place on another time line. */
export function samePlace(from: readonly number[], to: readonly number[], at: number): number {
  const n = shownAt(from, at);
  const since = at - (from[n - 1] ?? 0);
  return Math.min((to[n - 1] ?? 0) + since, to[n] ?? to[n - 1] ?? 0);
}

/** `1:05`, or `1:02:05` from an hour on. */
export function clock(ms: number): string {
  const s = Math.floor(Math.max(0, ms) / 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  const [h, m] = [Math.floor(s / 3600), Math.floor(s / 60) % 60];
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

const CUT: Record<string, string> = {
  too_large: "It reached the most that is kept: 20 MB for a shell, 256 KB for the output of a command. What came after is missing.",
  failed: "It could not be written any further. What came after is missing.",
  server_stopped: "The Forge server stopped while it was written. What came after is missing.",
};

/** Why a recording does not hold everything; empty when it does. */
export const cutText = (r: Pick<SessionRecording, "cut">): string => (r.cut ? (CUT[r.cut] ?? `Something is missing. Forge says: ${r.cut.replace(/_+/g, " ")}.`) : "");

/** When it is deleted, for a tooltip. */
export const keptUntil = (r: Pick<SessionRecording, "expires_at">): string => (r.expires_at ? `Kept until ${time(r.expires_at)}` : "");

/** A file name of plain characters: the place and the time come from the node's side. */
export function castName(place: string, startedAt: number): string {
  const name = place.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[-.]+/, "").slice(0, 60) || "session";
  const at = startedAt ? `-${new Date(startedAt).toISOString().slice(0, 19).replace(/:/g, "-")}` : "";
  return `${name}${at}.cast`;
}
