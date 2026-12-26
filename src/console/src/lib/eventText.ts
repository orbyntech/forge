// The words of an event line. Raw ids, job kinds and step names never appear
// here; the expanded row shows the ids.
import type { EventCategory, EventRef, EventSeverity, LiveEvent } from "../api/types";
import { duration } from "./format";

export const CATEGORY_LABEL: Record<EventCategory, string> = {
  deploy: "Deploys",
  service: "Services",
  site: "Sites",
  package: "Packages",
  container: "Containers",
  health: "Health",
  alert: "Alerts",
  certificate: "Certificates",
  config: "Configuration",
  release: "Releases",
  update: "Updates",
  node: "Nodes",
  network: "Network",
  other: "Other",
};

export const SEVERITY_LABEL: Record<EventSeverity, string> = { failure: "Failure", warning: "Warning", ok: "OK", info: "Info" };

/** Whether the item is still going, so its line shows a running time. */
export const isRunning = (ev: LiveEvent) => ev.type === "job" && ev.status === "running";

/** How long a job has run, or ran; null when the server did not say when it started. */
export function eventElapsed(ev: LiveEvent, now: number): number | null {
  if (ev.type !== "job") return null;
  const from = ev.started_at ?? ev.created_at;
  if (from === null) return null;
  // `at` is server time, so a browser clock that runs behind never counts backwards.
  const until = isRunning(ev) ? Math.max(now, ev.at) : (ev.finished_at ?? ev.at);
  return Math.max(0, until - from);
}

/** "Health check" inside a sentence: "health check"; "DNS update" stays. */
const inSentence = (s: string) => (/^[A-Z][a-z]/.test(s) ? s[0]!.toLowerCase() + s.slice(1) : s);

/** What a job is doing or how it ended: "Running: health check", "Failed at health check after 12s". Empty for other events. */
export function eventState(ev: LiveEvent): string {
  if (ev.type !== "job") return "";
  const step = ev.step_label ? inSentence(ev.step_label) : null;
  const ms = eventElapsed(ev, ev.at);
  const took = ms === null ? null : duration(ms);
  switch (ev.status) {
    case "queued":
      return "Queued";
    case "succeeded":
      return took ? `Succeeded in ${took}` : "Succeeded";
    case "failed":
      return `Failed${step ? ` at ${step}` : ""}${took ? ` after ${took}` : ""}`;
    case "cancelled":
      return took ? `Cancelled after ${took}` : "Cancelled";
    default:
      return step ? `Running: ${step}` : "Running";
  }
}

/** The reason or note beside the state. */
export function eventNote(ev: LiveEvent): string | null {
  return ev.type === "job" ? (ev.error ?? ev.detail) : ev.detail;
}

type RefKind = "service" | "stack" | "node" | "environment";
export interface NamedRef extends EventRef {
  kind: RefKind;
}
type TitlePart = { text: string; ref?: NamedRef };

const NAME_CHAR = /[\w.-]/;

/** Where `name` stands in `title` as a whole word, or -1 ("shop" is not in "shop-api"). */
function wordAt(title: string, name: string): number {
  for (let i = title.indexOf(name); i >= 0; i = title.indexOf(name, i + 1)) {
    if (!NAME_CHAR.test(title[i - 1] ?? " ") && !NAME_CHAR.test(title[i + name.length] ?? " ")) return i;
  }
  return -1;
}

/**
 * The title split so the names in it can be links, and the names it leaves
 * out, which the line shows after it. Some text always stays between the
 * names, because that text opens the job.
 */
export function titleParts(ev: LiveEvent): { parts: TitlePart[]; rest: NamedRef[] } {
  const refs: NamedRef[] = (["service", "stack", "environment", "node"] as const).flatMap((kind) => (ev[kind] ? [{ ...ev[kind], kind }] : []));
  let parts: TitlePart[] = [{ text: ev.title }];
  const rest: NamedRef[] = [];
  for (const ref of refs) {
    let found = false;
    const next = parts.flatMap((p): TitlePart[] => {
      const i = p.ref || found ? -1 : wordAt(p.text, ref.name);
      if (i < 0) return [p];
      found = true;
      return [{ text: p.text.slice(0, i) }, { text: ref.name, ref }, { text: p.text.slice(i + ref.name.length) }].filter((x) => x.text);
    });
    if (found && next.some((p) => !p.ref && p.text.trim())) parts = next;
    // A stack named like its service would only repeat the name; the details link it.
    else if (ref.kind !== "stack" || ref.name !== ev.service?.name) rest.push(ref);
  }
  return { parts, rest };
}

/** The whole line as plain text: for the tooltip, screen readers and search. */
export function eventLine(ev: LiveEvent): string {
  const names = titleParts(ev).rest.map((r) => r.name);
  return [[ev.title, ...names].join(" · "), eventState(ev), eventNote(ev)].filter(Boolean).join(": ");
}

/** The heading of a day in the list: "Today", "Yesterday", "24 Dec". */
export function dayLabel(at: number, now = Date.now()): string {
  const day = new Date(at).toDateString();
  if (day === new Date(now).toDateString()) return "Today";
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  if (day === yesterday.toDateString()) return "Yesterday";
  return new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "short" });
}
