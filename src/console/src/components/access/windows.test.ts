import { describe, expect, it } from "vitest";

import { DAYS, normWindow, normWindowStatus } from "../../api/accessWindows";
import { type WindowForm, daysText, emptyWindowForm, endsNextDay, hoursText, openingText, overlapOf, overlapText, statusText, weekStrip, windowBody, windowProblem } from "./windows";

const at = (iso: string) => Date.parse(iso);
/** A Monday; 13:00 in Amsterdam. */
const NOW = at("2027-01-04T12:00:00Z");
const ZONE = "Europe/Amsterdam";
const form = (x: Partial<WindowForm> = {}): WindowForm => ({ ...emptyWindowForm(), on: true, name: "Night maintenance", zone: ZONE, ...x });
const night = { from: at("2027-01-04T23:00:00Z"), until: at("2027-01-05T02:00:00Z") };

describe("the window form", () => {
  it("sends nothing while it is off, and every field while it is on", () => {
    expect(windowBody({ ...form(), on: false })).toBeUndefined();
    expect(windowProblem({ ...form({ name: "" }), on: false }, NOW)).toBeNull();
    expect(windowBody(form({ name: " Night ", days: ["fri", "mon"], lastDay: "2027-02-01", finish: "0", reason: true }))).toEqual({
      name: "Night",
      days: ["mon", "fri"],
      start: "00:00",
      end: "03:00",
      zone: ZONE,
      last_day: "2027-02-01",
      finish_minutes: 0,
      reason_required: true,
      skip_approval: false,
    });
  });

  it("names the first thing that is wrong", () => {
    const wrong = (x: Partial<WindowForm>) => windowProblem(form(x), NOW);
    expect(wrong({})).toBeNull();
    expect(wrong({ name: "  " })).toBe("Name the window");
    expect(wrong({ name: "x".repeat(81) })).toContain("80");
    expect(wrong({ end: "" })).toBe("Enter a start and an end time");
    expect(wrong({ days: [] })).toBe("Choose at least one day");
    expect(wrong({ firstDay: "2027-02-02", lastDay: "2027-02-01" })).toBe("The last day is before the first");
    expect(wrong({ lastDay: "2027-01-03" })).toBe("The last day has passed");
    expect(wrong({ lastDay: "2027-01-04" })).toBeNull();
    for (const finish of ["", "-1", "1.5", "241", "x"]) expect(wrong({ finish })).toContain("0 to 240");
  });

  it("sees that no chosen day is in the dates", () => {
    const dates = { firstDay: "2027-01-05", lastDay: "2027-01-06" };
    expect(windowProblem(form({ ...dates, days: ["mon"] }), NOW)).toContain("None of the chosen days");
    expect(windowProblem(form({ ...dates, days: ["wed"] }), NOW)).toBeNull();
    expect(windowProblem(form({ firstDay: "2027-01-10", lastDay: "2027-01-10", days: ["sun"] }), NOW)).toBeNull();
  });

  it("ends the next day when the end is not after the start", () => {
    expect([endsNextDay("22:00", "03:00"), endsNextDay("00:00", "00:00"), endsNextDay("00:00", "03:00")]).toEqual([true, true, false]);
  });
});

describe("a window in words", () => {
  it("shortens the days", () => {
    expect(daysText([...DAYS])).toBe("every day");
    expect(daysText(["mon", "tue", "wed", "thu", "fri"])).toBe("Mon to Fri");
    expect(daysText(["sat", "sun"])).toBe("Sat, Sun");
    expect(daysText(["mon", "wed", "fri"])).toBe("Mon, Wed, Fri");
    expect(daysText([])).toBe("on no day");
  });

  it("names the hours, the days and the zone", () => {
    expect(hoursText({ start: "22:00", end: "03:00", days: [...DAYS], zone: ZONE })).toBe("22:00 to 03:00 the next day, every day (Europe/Amsterdam)");
    expect(hoursText({ start: "00:00", end: "03:00", days: ["mon"], zone: "UTC", first_day: "2027-01-04", last_day: "2027-01-04" })).toBe("00:00 to 03:00, Mon, on 2027-01-04 (UTC)");
  });

  it("says when it opens and closes, by the clock of its zone", () => {
    const s = { open: false, changes_at: night.from, openings: [night] };
    expect(statusText(s, ZONE, NOW)).toBe("Opens Tue 00:00");
    // The list was read before it opened.
    expect(statusText(s, ZONE, night.from + 1)).toBe("Open until 03:00");
    expect(statusText({ open: true, changes_at: at("2027-01-05T02:00:00Z"), openings: [] }, ZONE, NOW)).toBe("Open until Tue 03:00");
    expect(statusText({ open: false, changes_at: at("2027-03-01T23:00:00Z"), openings: [] }, ZONE, NOW)).toBe("Opens 2 Mar 2027 00:00");
    expect(statusText({ open: false, changes_at: null, openings: [] }, ZONE, NOW)).toBe("Does not open again");
    expect(statusText(s, "Not/AZone", NOW)).toBe("Opens Mon 23:00 UTC");
    expect(openingText(night, ZONE)).toBe("Tue 00:00 to 03:00");
    expect(openingText(night, "UTC")).toBe("Mon 23:00 to Tue 02:00");
  });
});

describe("the week strip", () => {
  it("places openings and days from now on", () => {
    const { bars, days } = weekStrip([{ from: NOW - 3_600_000, until: NOW + 84 * 3_600_000 }, night], ZONE, NOW);
    expect(bars[0]).toMatchObject({ left: 0, width: 50 });
    expect(bars[1]?.left).toBeCloseTo((11 / 168) * 100);
    expect(days.map((d) => d.label)).toEqual(["Tue", "Wed", "Thu", "Fri", "Sat", "Sun", "Mon"]);
    expect(days[0]?.left).toBeCloseTo((11 / 168) * 100);
  });

  it("follows the clocks when they change", () => {
    // Clocks go forward on Sunday 28 March 2027 in Amsterdam.
    const { days } = weekStrip([], ZONE, at("2027-03-27T12:00:00Z"));
    expect(days.map((d) => Math.round((d.left / 100) * 168))).toEqual([11, 34, 58, 82, 106, 130, 154]);
  });
});

describe("access without hours", () => {
  const always = [{ name: "Operator", actions: ["terminal.open", "deploy.run"] }, { name: "Viewer", actions: ["server.read"] }];

  it("tells a window that limits nothing from one that limits a part", () => {
    const all = overlapOf(["terminal.open"], always);
    expect(all).toEqual({ shared: 1, total: 1, names: ["Operator"] });
    expect(overlapText("Ann", "Night shift", all!)).toBe("The hours limit nothing: at any time, Ann has everything Night shift gives here, through Operator.");
    const part = overlapOf(["terminal.open", "server.read", "files.write"], always);
    expect(overlapText("Ann", "Night shift", part!)).toBe("The hours limit only a part: at any time, Ann has 2 of the 3 actions of Night shift here, through Operator and Viewer.");
    expect(overlapOf(["files.write"], always)).toBeNull();
  });
});

describe("what the server sends", () => {
  it("survives missing fields", () => {
    expect(normWindow(undefined)).toBeNull();
    expect(normWindow({ days: ["sun", "mon", "noday"] })).toMatchObject({ name: "", days: ["mon", "sun"], first_day: null, finish_minutes: 0 });
    expect(normWindowStatus({ openings: [null, { from: 5 }, { from: 5, until: 9 }] })).toEqual({ open: false, changes_at: null, openings: [{ from: 5, until: 9 }] });
    expect(hoursText(normWindow({})!)).toContain("zone not known");
  });
});
