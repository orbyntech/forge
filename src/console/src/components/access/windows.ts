// The pure parts of access windows (D-335): the form and its request body,
// where a window stands in words, the week strip, and when a window limits
// nothing because the person has the access anyway.
import { type AccessWindow, DAYS, type Day, type NewWindow, type Opening, type WindowStatus } from "../../api/accessWindows";
import { browserZone, knownZone, zoneReader } from "../../lib/zones";

const DAY_MS = 86_400_000;
/** The longest name, and the longest a command may go on (the server's limits). */
const LONGEST_NAME = 80;
const MOST_FINISH_MINUTES = 240;

export const DAY_LABEL: Record<Day, string> = { mon: "Mon", tue: "Tue", wed: "Wed", thu: "Thu", fri: "Fri", sat: "Sat", sun: "Sun" };

// ------------------------------------------------------------------ the form

/** Hours on some days, in a zone. */
export interface HoursForm {
  /** `HH:MM`. */
  start: string;
  end: string;
  zone: string;
  days: Day[];
}

export interface WindowForm extends HoursForm {
  /** Off: the assignment always grants. */
  on: boolean;
  name: string;
  /** `YYYY-MM-DD`, or empty. */
  firstDay: string;
  lastDay: string;
  /** As typed. */
  finish: string;
  reason: boolean;
  skipApproval: boolean;
}

export const emptyWindowForm = (): WindowForm => ({
  on: false,
  name: "",
  start: "00:00",
  end: "03:00",
  zone: browserZone() || "UTC",
  days: [...DAYS],
  firstDay: "",
  lastDay: "",
  finish: "15",
  reason: false,
  skipApproval: false,
});

/** Whether the window ends on the day after it opened. Equal times are a whole day. */
export const endsNextDay = (start: string, end: string): boolean => end <= start;

const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

/** Whether a chosen day lies between the first and the last one. */
function everOpens(form: WindowForm): boolean {
  const from = Date.parse(`${form.firstDay}T00:00:00Z`);
  const to = Date.parse(`${form.lastDay}T00:00:00Z`);
  if (Number.isNaN(from) || Number.isNaN(to) || to - from >= 6 * DAY_MS) return true;

  for (let at = from; at <= to; at += DAY_MS) {
    // Sunday is 0 in JavaScript and the last of DAYS.
    if (form.days.includes(DAYS[(new Date(at).getUTCDay() + 6) % 7]!)) return true;
  }
  return false;
}

/** What is wrong with the hours, or `null`. */
export function hoursProblem(form: HoursForm): string | null {
  if (!TIME.test(form.start) || !TIME.test(form.end)) return "Enter a start and an end time";
  if (!form.zone) return "Choose a time zone";
  return form.days.length ? null : "Choose at least one day";
}

/** The first thing that keeps the window from being sent, or `null`. */
export function windowProblem(form: WindowForm, now: number): string | null {
  if (!form.on) return null;
  const name = form.name.trim();
  const finish = Number(form.finish);

  if (!name) return "Name the window";
  if ([...name].length > LONGEST_NAME) return `The name is longer than ${LONGEST_NAME} characters`;
  const hours = hoursProblem(form);
  if (hours) return hours;
  if (form.firstDay && form.lastDay && form.lastDay < form.firstDay) return "The last day is before the first";
  if (form.lastDay && form.lastDay < zoneReader(form.zone)(now).day) return "The last day has passed";
  if (!everOpens(form)) return "None of the chosen days is between the first and the last day";
  if (!form.finish.trim() || !Number.isInteger(finish) || finish < 0 || finish > MOST_FINISH_MINUTES) return `Minutes to finish: 0 to ${MOST_FINISH_MINUTES}`;
  return null;
}

/** The request for a form without a problem; `undefined` when it always grants. */
export function windowBody(form: WindowForm): NewWindow | undefined {
  if (!form.on) return undefined;
  return {
    name: form.name.trim(),
    days: DAYS.filter((d) => form.days.includes(d)),
    start: form.start,
    end: form.end,
    zone: form.zone,
    ...(form.firstDay ? { first_day: form.firstDay } : {}),
    ...(form.lastDay ? { last_day: form.lastDay } : {}),
    finish_minutes: Number(form.finish),
    reason_required: form.reason,
    skip_approval: form.skipApproval,
  };
}

// ------------------------------------------------------------------ in words

/** `every day`, `Mon to Fri` or `Mon, Wed`. */
export function daysText(days: readonly Day[]): string {
  const at = DAYS.flatMap((d, i) => (days.includes(d) ? [i] : []));
  const first = at[0];
  const last = at[at.length - 1];
  if (first === undefined || last === undefined) return "on no day";
  if (at.length === DAYS.length) return "every day";
  if (at.length > 2 && last - first === at.length - 1) return `${DAY_LABEL[DAYS[first]!]} to ${DAY_LABEL[DAYS[last]!]}`;
  return at.map((i) => DAY_LABEL[DAYS[i]!]).join(", ");
}

type Hours = Pick<AccessWindow, "start" | "end" | "days" | "zone"> & { first_day?: string | null; last_day?: string | null };

/** `22:00 to 03:00 the next day, Mon to Fri (Europe/Amsterdam)`. */
export function hoursText(w: Hours): string {
  const only = w.first_day && w.last_day ? (w.first_day === w.last_day ? `, on ${w.first_day}` : `, ${w.first_day} to ${w.last_day}`) : w.first_day ? `, from ${w.first_day}` : w.last_day ? `, until ${w.last_day}` : "";
  return `${w.start || "?"} to ${w.end || "?"}${w.start && w.end && endsNextDay(w.start, w.end) ? " the next day" : ""}, ${daysText(w.days)}${only} (${w.zone || "zone not known"})`;
}

/** Where the window stands at `now`. The list may be a minute old, so the openings decide. */
export function standsNow(s: WindowStatus, now: number): { open: boolean; until: number | null } {
  const current = s.openings.find((o) => o.from <= now && now < o.until);
  if (current) return { open: true, until: current.until };
  const next = s.openings.find((o) => o.from > now);
  if (next) return { open: false, until: next.from };

  const known = s.changes_at !== null && s.changes_at > now ? s.changes_at : null;
  return { open: s.open && known !== null, until: known };
}

/** `Open until 03:00`, `Opens Tue 00:00` or `Does not open again`, by the clock of the window's zone. */
export function statusText(s: WindowStatus, zone: string, now: number): string {
  const { open, until } = standsNow(s, now);
  if (until === null) return "Does not open again";

  const read = zoneReader(zone);
  const t = read(until);
  const when = open && t.day === read(now).day ? t.clock : until - now < 6 * DAY_MS ? `${t.weekday} ${t.clock}` : `${t.date} ${t.clock}`;
  // UTC stands in for a zone this browser does not know.
  return `${open ? "Open until" : "Opens"} ${when}${knownZone(zone) === zone ? "" : " UTC"}`;
}

/** One opening: `Tue 00:00 to 03:00`. */
export function openingText(o: Opening, zone: string): string {
  const read = zoneReader(zone);
  const from = read(o.from);
  const until = read(o.until);
  return `${from.weekday} ${from.clock} to ${from.day === until.day ? "" : `${until.weekday} `}${until.clock}`;
}

// ------------------------------------------------------------------ the week

interface WeekStrip {
  /** Openings in percent of the strip. */
  bars: { left: number; width: number; opening: Opening }[];
  /** Where a day begins in the window's zone. */
  days: { left: number; label: string }[];
}

const QUARTER = 15 * 60_000;

/** The seven days from `now` on. */
export function weekStrip(openings: readonly Opening[], zone: string, now: number): WeekStrip {
  const span = 7 * DAY_MS;
  const percent = (at: number) => (Math.min(Math.max(at - now, 0), span) / span) * 100;
  const bars = openings
    .filter((o) => o.until > now && o.from < now + span)
    .map((opening) => ({ left: percent(opening.from), width: percent(opening.until) - percent(opening.from), opening }));

  // Midnight is on a quarter of an hour in every zone, whatever the clocks did.
  const read = zoneReader(zone);
  const days: WeekStrip["days"] = [];
  let day = read(now).day;
  for (let at = Math.ceil(now / QUARTER) * QUARTER; at < now + span; at += QUARTER) {
    const t = read(at);
    if (t.day !== day) days.push({ left: percent(at), label: t.weekday });
    day = t.day;
  }
  return { bars, days };
}

// ------------------------------------------------------------------ access without hours

/** Access somebody has at every hour. */
export interface StandingAccess {
  /** Such as `Operator via group platform-oncall`. */
  name: string;
  actions: readonly string[];
}

interface Overlap {
  /** Actions of the window that are granted at every hour anyway. */
  shared: number;
  total: number;
  /** What gives them. */
  names: string[];
}

/** What of `actions` other access gives at every hour; `null` when nothing. */
export function overlapOf(actions: readonly string[], standing: readonly StandingAccess[]): Overlap | null {
  const inWindow = new Set(actions);
  const from = standing.filter((s) => s.actions.some((a) => inWindow.has(a)));
  const always = new Set(from.flatMap((s) => s.actions));
  const shared = [...inWindow].filter((a) => always.has(a)).length;
  return shared ? { shared, total: inWindow.size, names: [...new Set(from.map((s) => s.name))] } : null;
}

/** Says that a window limits nothing, or only part. */
export function overlapText(who: string, role: string, o: Overlap): string {
  const names = o.names.length > 1 ? `${o.names.slice(0, -1).join(", ")} and ${o.names[o.names.length - 1]}` : o.names[0];
  if (o.shared === o.total) return `The hours limit nothing: at any time, ${who} has everything ${role} gives here, through ${names}.`;
  return `The hours limit only a part: at any time, ${who} has ${o.shared} of the ${o.total} actions of ${role} here, through ${names}.`;
}
