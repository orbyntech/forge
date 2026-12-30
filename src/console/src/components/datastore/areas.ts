import type { DataStoreView, StoreArea, StoreAreaView, StoreHistory } from "../../api/datastore";

export const LABEL: Record<StoreArea, string> = {
  jobs: "Jobs",
  health_history: "Health history",
  deployments: "Deployments",
  activity: "Live events",
  alarms: "Alarms",
  notifications: "Notifications",
  audit_log: "Audit log",
  command_log: "Terminal commands",
  configuration: "Configuration",
};

/** The order of the bar: what can be cleared in colour, then the rest in greys (`--ds-1` to `--ds-9`). */
const ORDER = Object.keys(LABEL) as StoreArea[];

/** The colour follows the data, never its size. */
export const colorOf = (a: StoreArea) => `var(--ds-${ORDER.indexOf(a) + 1})`;

/** The areas in the order of the bar. */
export const inOrder = (v: Pick<DataStoreView, "areas">) => [...v.areas].sort((a, b) => ORDER.indexOf(a.area) - ORDER.indexOf(b.area));

type Clearable = StoreAreaView & { area: StoreHistory; clear_min_days: number };

export const isClearable = (a: StoreAreaView): a is Clearable => a.clear_min_days !== null;

/** What clearing deletes, one and many of them, and what it leaves. */
export const CLEARING: Record<StoreHistory, { one: string; many: string; stays: string; table: string }> = {
  jobs: {
    one: "finished job",
    many: "finished jobs",
    stays: "The last job of each service, stack and package stays, and so do jobs that Forge still refers to.",
    table: "jobs",
  },
  health_history: { one: "past health value", many: "past health values", stays: "The current values stay.", table: "observation_history" },
  deployments: {
    one: "finished deployment",
    many: "finished deployments",
    stays: "The 10 newest and the last successful one of each service stay. You can still roll back.",
    table: "deployments",
  },
  activity: { one: "live event", many: "live events", stays: "Newer events stay.", table: "activity" },
  alarms: { one: "alarm that is over", many: "alarms that are over", stays: "Firing alarms stay, and those with a message still to send.", table: "alarms" },
  notifications: { one: "settled message", many: "settled messages", stays: "Messages waiting to be sent stay.", table: "notification_deliveries" },
};

/** "1 finished job", "12,840 finished jobs". */
export const entriesText = (what: StoreHistory, n: number) => `${n.toLocaleString("en-US")} ${n === 1 ? CLEARING[what].one : CLEARING[what].many}`;

/** About how much room `entries` of an area take: their share of its main table, applied to all its tables. */
export function roomOf(a: StoreAreaView & { area: StoreHistory }, entries: number): number {
  const rows = a.tables.find((t) => t.name === CLEARING[a.area].table)?.rows ?? 0;
  return rows > 0 ? Math.round(a.bytes * Math.min(1, entries / rows)) : 0;
}

/** Why there is nothing to clear at this age. */
export const nothingText = (a: Pick<StoreAreaView, "keep_days">, days: number) =>
  a.keep_days !== null && a.keep_days <= days ? `Forge already deletes these after ${a.keep_days} days` : "Nothing is that old";
