// Time zones: the ones the browser knows, and times written in one of them.

/** The browser's own zone; empty when it does not say. */
export const browserZone = (): string => Intl.DateTimeFormat().resolvedOptions().timeZone || "";

/** Zones the browser knows and `current`, by region, without UTC. The server checks the choice. */
export function zoneGroups(current: string): [string, string[]][] {
  const groups = new Map<string, string[]>();
  const names = new Set([...(Intl.supportedValuesOf?.("timeZone") ?? []), current]);
  names.delete("UTC");
  names.delete("");

  for (const n of [...names].sort()) {
    const region = n.includes("/") ? n.slice(0, n.indexOf("/")) : "Other";
    groups.set(region, [...(groups.get(region) ?? []), n]);
  }

  return [...groups];
}

/** `zone`, or UTC when the browser does not know it (an older browser, a newer zone). */
export function knownZone(zone: string): string {
  try {
    new Intl.DateTimeFormat("en", { timeZone: zone || "UTC" });
    return zone || "UTC";
  } catch {
    return "UTC";
  }
}

interface ZonedTime {
  /** `YYYY-MM-DD`. */
  day: string;
  /** `Tue`. */
  weekday: string;
  /** `9 Mar 2027`. */
  date: string;
  /** `HH:MM`. */
  clock: string;
}

/** Reads times (epoch ms) as a clock in `zone` shows them. */
export function zoneReader(zone: string): (ms: number) => ZonedTime {
  const f = new Intl.DateTimeFormat("en-GB", { timeZone: knownZone(zone), weekday: "short", year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  const long = new Intl.DateTimeFormat("en-GB", { timeZone: knownZone(zone), day: "numeric", month: "short", year: "numeric" });

  return (ms) => {
    const p = Object.fromEntries(f.formatToParts(ms).map((x) => [x.type, x.value]));
    return { day: `${p.year}-${p.month}-${p.day}`, weekday: p.weekday ?? "", date: long.format(ms), clock: `${p.hour}:${p.minute}` };
  };
}
