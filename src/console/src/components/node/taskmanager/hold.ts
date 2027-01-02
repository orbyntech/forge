// Keeps the order of the task manager's list still while the pointer is on
// it: what was there when the pointer came keeps its place, by the figures of
// that moment, and what starts later goes to the end. Pure, so it is unit
// tested.
import type { SortValue } from "../../ui/datatable-rows";

/** A list as it was when the pointer came: each row by its key, and the rows of each app. */
export interface Held<R> {
  /** The search the node answered then, `null` while it was busy with another: its answer to a new one is a new list. */
  filter: string | null;
  rows: Map<string, R>;
  apps: Map<string, R[]>;
}

/** Remembers `rows`, the node's answer to the search `filter`. */
export function hold<R>(rows: R[], key: (r: R) => string, app: (r: R) => string, filter: string | null): Held<R> {
  const apps = new Map<string, R[]>();
  for (const r of rows) apps.set(app(r), [...(apps.get(app(r)) ?? []), r]);
  return { filter, rows: new Map(rows.map((r) => [key(r), r])), apps };
}

/** What to sort a row by: its value when it was held. `null`, so last, when it started since. */
export function rowValue<R>(held: Held<R> | null, key: (r: R) => string, of: (r: R) => string | number): (r: R) => SortValue {
  if (!held) return of;
  return (r) => {
    const then = held.rows.get(key(r));
    return then === undefined ? null : of(then);
  };
}

/**
 * The rows to sort an app by, of which `shown` are on the list: as they were
 * when held, also those that ended since. None when the app started since.
 * `exists` says whether a row still runs: one that runs and is not shown was
 * filtered out, so it does not count.
 */
export function appRows<R>(held: Held<R> | null, key: (r: R) => string, app: (r: R) => string, shown: R[], exists: (key: string) => boolean): R[] {
  const first = shown[0];
  if (!held || !first) return shown;
  const on = new Set(shown.map(key));
  return (held.apps.get(app(first)) ?? []).filter((r) => on.has(key(r)) || !exists(key(r)));
}
