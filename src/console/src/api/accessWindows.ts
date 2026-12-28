// Access windows (D-335): the hours in which an assignment grants anything.
// Types and normalizers; `accessControl.ts` sends and reads them.

export const DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] as const;
export type Day = (typeof DAYS)[number];

export interface AccessWindow {
  name: string;
  /** The days on which it opens; past midnight it belongs to the day before. */
  days: Day[];
  /** `HH:MM`. */
  start: string;
  /** `HH:MM`; at or before `start`: on the next day. */
  end: string;
  /** An IANA time zone. */
  zone: string;
  /** `YYYY-MM-DD`. */
  first_day: string | null;
  last_day: string | null;
  /** Minutes a running command may go on after it closed. */
  finish_minutes: number;
  /** A shell or command in it needs a reason. */
  reason_required: boolean;
  /** Rules that ask for an approval do not hold in it. */
  skip_approval: boolean;
}

/** The body of a new window; `first_day` and `last_day` are left out when open. */
export type NewWindow = Omit<AccessWindow, "first_day" | "last_day"> & { first_day?: string; last_day?: string };

/** One time a window is open (epoch ms). */
export interface Opening {
  from: number;
  until: number;
}

export interface WindowStatus {
  open: boolean;
  /** When that changes; `null` when it does not open again. */
  changes_at: number | null;
  /** The openings of the next seven days, the present one included. */
  openings: Opening[];
}

type Obj = Record<string, unknown>;
const obj = (x: unknown): Obj | null => (x && typeof x === "object" && !Array.isArray(x) ? (x as Obj) : null);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** `null` for an assignment that always grants. */
export function normWindow(v: unknown): AccessWindow | null {
  const o = obj(v);
  if (!o) return null;
  return {
    name: str(o.name),
    days: DAYS.filter((d) => Array.isArray(o.days) && o.days.includes(d)),
    start: str(o.start),
    end: str(o.end),
    zone: str(o.zone),
    first_day: str(o.first_day) || null,
    last_day: str(o.last_day) || null,
    finish_minutes: num(o.finish_minutes) ?? 0,
    reason_required: o.reason_required === true,
    skip_approval: o.skip_approval === true,
  };
}

export function normWindowStatus(v: unknown): WindowStatus | null {
  const o = obj(v);
  if (!o) return null;
  return {
    open: o.open === true,
    changes_at: num(o.changes_at),
    openings: (Array.isArray(o.openings) ? o.openings : []).flatMap((x) => {
      const from = num(obj(x)?.from);
      const until = num(obj(x)?.until);
      return from !== null && until !== null && from < until ? [{ from, until }] : [];
    }),
  };
}
