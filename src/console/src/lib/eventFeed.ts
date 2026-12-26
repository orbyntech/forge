// The list behind the live events panel: merging history with live changes,
// what is shown, and what counts as unread. Pure; `api/eventFeed.ts` feeds it.
import type { EventCategory, EventSeverity, LiveEvent } from "../api/types";
import { CATEGORY_LABEL, SEVERITY_LABEL, eventLine } from "./eventText";
import { CATEGORIES, SEVERITIES } from "./liveEvent";

/** Events kept in the browser. */
const MAX_EVENTS = 500;

/** How far along a job is, to order two changes of the same millisecond. */
function rank(ev: LiveEvent): number {
  if (ev.type !== "job") return 0;
  return ev.status === "queued" ? 0 : ev.status === "running" ? 1 : 2;
}

const supersedes = (next: LiveEvent, held: LiveEvent) => next.at > held.at || (next.at === held.at && rank(next) >= rank(held));

/** A routine check that went well: hidden unless asked for, and the first to go when the list is full. */
const isRoutine = (ev: LiveEvent) => ev.background && ev.severity !== "failure";

/**
 * `held` with `incoming` merged by id: the newer change of an item wins and
 * keeps the item's place. Sorted by when each item began, oldest first. Over
 * `max`, routine checks go first, then what changed longest ago.
 */
export function mergeEvents(held: LiveEvent[], incoming: LiveEvent[], max = MAX_EVENTS): LiveEvent[] {
  const byId = new Map(held.map((e) => [e.id, e]));
  let changed = false;
  for (const next of incoming) {
    const old = byId.get(next.id);
    if (old && !supersedes(next, old)) continue;
    byId.set(next.id, old && old.start < next.start ? { ...next, start: old.start } : next);
    changed = true;
  }
  if (!changed) return held;

  let list = [...byId.values()];
  if (list.length > max) list = list.sort((a, b) => Number(isRoutine(a)) - Number(isRoutine(b)) || b.at - a.at).slice(0, max);
  return list.sort((a, b) => a.start - b.start || (a.id < b.id ? -1 : 1));
}

/** Server time of the newest change held; 0 when there is none. */
export const newestAt = (events: LiveEvent[]) => events.reduce((m, e) => Math.max(m, e.at), 0);

/** Chosen filter values; an empty list means any. Nodes and environments go by name. */
export interface EventFilters {
  q: string;
  environment: string[];
  node: string[];
  category: string[];
  severity: string[];
}

export const NO_FILTERS: EventFilters = { q: "", environment: [], node: [], category: [], severity: [] };

/** How many filters are set, the search included. */
export const activeFilters = (f: EventFilters) => [f.q.trim(), f.environment.length, f.node.length, f.category.length, f.severity.length].filter(Boolean).length;

const passes = (chosen: string[], value: string | undefined) => chosen.length === 0 || (value !== undefined && chosen.includes(value));

function matches(ev: LiveEvent, f: EventFilters, words: string[]): boolean {
  if (!passes(f.environment, ev.environment?.name) || !passes(f.node, ev.node?.name) || !passes(f.category, ev.category) || !passes(f.severity, ev.severity)) return false;
  if (!words.length) return true;
  const hay = [eventLine(ev), ev.service?.name, ev.actor ?? "Forge", ev.id, ev.type === "job" ? ev.job_id : ""].join(" ").toLowerCase();
  return words.every((w) => hay.includes(w));
}

export interface EventView {
  shown: LiveEvent[];
  /** Events held since the last Clear, before filters and hiding. */
  total: number;
  /** Routine checks left out because the switch is off. */
  hidden: number;
}

/** What the panel shows: changes since `cleared`, without routine checks unless `background`, that pass the filters. */
export function viewEvents(events: LiveEvent[], opts: { cleared: number; background: boolean; filters: EventFilters }): EventView {
  const held = events.filter((e) => e.at > opts.cleared);
  const listed = opts.background ? held : held.filter((e) => !isRoutine(e));
  const words = opts.filters.q.toLowerCase().split(/\s+/).filter(Boolean);
  return { shown: listed.filter((e) => matches(e, opts.filters, words)), total: held.length, hidden: held.length - listed.length };
}

export interface Unread {
  count: number;
  /** At least one failure, not only warnings. */
  failed: boolean;
}

/** Failures and warnings that changed after `since`, leaving out what the panel would hide. */
export function unreadEvents(events: LiveEvent[], since: number, background: boolean): Unread {
  const list = events.filter((e) => e.at > since && (e.severity === "failure" || e.severity === "warning") && (background || !isRoutine(e)));
  return { count: list.length, failed: list.some((e) => e.severity === "failure") };
}

interface Option {
  value: string;
  label: string;
  count: number;
}

function counted<T extends string>(values: (T | undefined)[]): Map<T, number> {
  const m = new Map<T, number>();
  for (const v of values) if (v !== undefined) m.set(v, (m.get(v) ?? 0) + 1);
  return m;
}

const byName = (values: (string | undefined)[]): Option[] =>
  [...counted(values)].map(([value, count]) => ({ value, label: value, count })).sort((a, b) => a.label.localeCompare(b.label, undefined, { numeric: true }));

function listed<T extends string>(all: readonly T[], labels: Record<T, string>, values: T[]): Option[] {
  const n = counted(values);
  return all.filter((v) => n.has(v)).map((value) => ({ value, label: labels[value], count: n.get(value) ?? 0 }));
}

/** The filter choices the events offer, with how many events have each. */
export function eventOptions(events: LiveEvent[]): { environment: Option[]; node: Option[]; category: Option[]; severity: Option[] } {
  return {
    environment: byName(events.map((e) => e.environment?.name)),
    node: byName(events.map((e) => e.node?.name)),
    category: listed<EventCategory>(CATEGORIES, CATEGORY_LABEL, events.map((e) => e.category)),
    severity: listed<EventSeverity>(SEVERITIES, SEVERITY_LABEL, events.map((e) => e.severity)),
  };
}
