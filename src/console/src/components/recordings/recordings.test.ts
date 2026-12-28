import { describe, expect, it } from "vitest";

import { normPolicy } from "../../api/recordings";
import { type Cast, castName, clock, cutText, parseCast, samePlace, shownAt } from "./cast";
import { evenTimes, realTimes, tookScreen } from "./pace";
import { Painter, type Screen } from "./painter";
import { policyOf, policyText, spaceText } from "./policy";

const HEAD = '{"version":2,"width":80,"height":24,"timestamp":1700000000}';
const file = (...lines: string[]) => [HEAD, ...lines].join("\n");
const cast = (...at: number[]): Cast => ({ size: { cols: 80, rows: 24 }, events: at.map((a) => ({ at: a, text: `${a};` })), endsEarly: false, unread: 0 });

describe("reading a recording", () => {
  it("reads output and sizes", () => {
    expect(parseCast(`${file('[0.25,"o","a\\u001b[1m"]', '[1.5,"r","100x30"]')}\n`)).toEqual({
      size: { cols: 80, rows: 24 },
      events: [
        { at: 250, text: "a\u001b[1m" },
        { at: 1500, size: { cols: 100, rows: 30 } },
      ],
      endsEarly: false,
      unread: 0,
    });
  });

  it("keeps what is there when the file ends in the middle of a line", () => {
    for (const cut of ['[2.0,"o","hal', "[2", '[2.0,"o"']) expect(parseCast(file('[1,"o","a"]', cut))).toMatchObject({ events: [{ at: 1000 }], endsEarly: true, unread: 0 });
  });

  it("leaves out lines that say nothing, and events it does not play", () => {
    const c = parseCast(file("nonsense", '["1","o","x"]', '[-1,"o","x"]', '[1,"r","wide"]', "{}", '[1,"i","typed"]', '[2,"m","mark"]', '[3,"o","end"]'));
    expect(c).toMatchObject({ events: [{ at: 3000, text: "end" }], unread: 5, endsEarly: false });
  });

  it("never lets time run back, and keeps sizes a browser can draw", () => {
    const c = parseCast(file('[5,"o","a"]', '[2,"o","b"]', '[6,"r","99999x0"]'));
    expect(c?.events).toEqual([{ at: 5000, text: "a" }, { at: 5000, text: "b" }, { at: 6000, size: { cols: 500, rows: 1 } }]);
  });

  it("refuses what is no recording", () => {
    for (const bad of ["", "null", "<html>", '{"version":3,"width":80,"height":24}', '{"version":2}']) expect(parseCast(bad)).toBeNull();
    expect(parseCast(HEAD)).toMatchObject({ events: [], endsEarly: false });
  });
});

describe("time lines", () => {
  const c = cast(1_000, 61_000, 62_000);
  const [real, short] = [realTimes(c), evenTimes(c)];

  it("cuts long pauses to one second", () => {
    expect(real).toEqual([1_000, 61_000, 62_000]);
    expect(short).toEqual([1_000, 2_000, 3_000]);
  });

  it("knows what has been shown", () => {
    expect([0, 999, 1_000, 60_999, 62_000, 99_999].map((at) => shownAt(real, at))).toEqual([0, 0, 1, 1, 3, 3]);
    expect(shownAt([], 5)).toBe(0);
  });

  it("stays at the same place when pauses are skipped or not", () => {
    expect(samePlace(real, short, 30_000)).toBe(2_000);
    expect(samePlace(real, short, 61_500)).toBe(2_500);
    expect(samePlace(short, real, 2_500)).toBe(61_500);
    expect(samePlace([], [], 0)).toBe(0);
  });

  it("writes times", () => {
    expect([0, 65_900, 3_725_000].map(clock)).toEqual(["0:00", "1:05", "1:02:05"]);
  });
});

describe("the even pace", () => {
  const timesOf = (...lines: string[]) => evenTimes(parseCast(file(...lines))!).map(Math.round);
  const output = (at: number, text: string) => JSON.stringify([at, "o", text]);

  it("shows a line at a time, however fast they came", () => {
    expect(timesOf(output(0, "a\r\nb\r\nc\r\n"))).toEqual([300, 600, 900]);
    expect(timesOf(output(0, "a\r\n"), output(0.001, "b\r\n"), output(5, "c\r\n"))).toEqual([300, 600, 1_600]);
  });

  it("shows typing as it was typed", () => {
    expect(timesOf(output(0, "$ "), output(0.5, "l"), output(0.7, "s"), output(0.9, "\r\n"), output(0.91, "file\r\n"))).toEqual([300, 800, 1_000, 1_200, 1_500]);
  });

  it("takes twenty seconds at most for one long output", () => {
    expect(timesOf(output(0, "x\r\n".repeat(30_000))).at(-1)).toBe(20_000);
  });

  it("draws the screen of a program in one go", () => {
    expect(timesOf(output(0, "\u001b[H1\r\n2\r\n3"), output(3, "\u001b[H4\r\n5"))).toEqual([0, 0, 0, 1_000, 1_000]);
    // `clear` draws nothing.
    expect(timesOf(output(0, "\u001b[H\u001b[2J\u001b[3J$ "), output(0.01, "a\r\nb\r\n"))).toEqual([300, 310, 610]);
    // In vi until it ends.
    const vi = [output(0, "\u001b[?1049h"), output(0.2, "~\r\n~\r\n"), output(0.4, "\u001b[?1049l"), output(0.6, "a\r\nb\r\n")];
    expect(timesOf(...vi)).toEqual([0, 200, 200, 400, 600, 900]);
    expect(tookScreen(parseCast(file(...vi))!)).toBe(true);
    expect(tookScreen(parseCast(file(output(0, "a")))!)).toBe(false);
  });
});

describe("drawing", () => {
  /** A terminal that takes its time, as xterm does. */
  function screen() {
    const log: string[] = [];
    const s: Screen = { write: (d, done) => { log.push(d); setTimeout(done, 0); }, resize: (c, r) => log.push(`${c}x${r}`), reset: () => log.push("reset") };
    return { log, s };
  }
  const settled = async (log: string[]) => {
    for (let n = -1; n !== log.length; ) {
      n = log.length;
      await new Promise((r) => setTimeout(r, 5));
    }
  };

  it("writes output in one go up to a new size", async () => {
    const { log, s } = screen();
    const c = parseCast(file('[1,"o","a"]', '[2,"o","b"]', '[3,"r","100x30"]', '[4,"o","c"]'))!;
    new Painter(s, c).show(4);
    await settled(log);
    expect(log).toEqual(["80x24", "ab", "100x30", "c"]);
  });

  it("starts over to go back, and skips places nobody waits for", async () => {
    const { log, s } = screen();
    const p = new Painter(s, cast(1, 2, 3));
    p.show(3);
    p.show(2);
    p.show(1);
    await settled(log);
    expect(log).toEqual(["80x24", "1;2;3;", "\x18", "reset", "80x24", "1;"]);
  });

  it("says when everything is drawn", async () => {
    const { log, s } = screen();
    await new Painter(s, cast(1, 2, 3)).show(3);
    expect(log.at(-1)).toBe("1;2;3;");
    await new Painter(s, cast()).show(0);
  });

  it("stops when the player closes", async () => {
    const { log, s } = screen();
    const p = new Painter(s, cast(1, 2));
    p.show(1);
    p.stop();
    p.show(2);
    await settled(log);
    expect(log).toEqual(["80x24", "1;"]);
  });
});

describe("words and names", () => {
  it("says why something is missing", () => {
    expect(cutText({ cut: "" })).toBe("");
    expect(cutText({ cut: "too_large" })).toMatch(/20 MB for a shell/);
    expect(cutText({ cut: "disk_full" })).toBe("Something is missing. Forge says: disk full.");
  });

  it("makes a plain file name", () => {
    expect(castName("lab-a", 1_700_000_000_000)).toBe("lab-a-2023-11-14T22-13-20.cast");
    expect(castName("../../etc/x y", 0)).toBe("etc-x-y.cast");
    expect(castName("", 0)).toBe("session.cast");
  });
});

describe("the setting", () => {
  it("is not known when a part of it is missing or new", () => {
    expect(normPolicy({ record: "protected", keep_days: 30, required: false })).toEqual({ record: "protected", keep_days: 30, required: false, max_gb: null, used_bytes: null });
    for (const raw of [null, {}, { record: "some", keep_days: 30, required: false }, { record: "nowhere", required: true }]) expect(normPolicy(raw)).toBeNull();
  });

  it("takes 1 to 365 whole days", () => {
    expect(policyOf({ record: "everywhere", keep: " 60 ", max: "10", required: true })).toEqual({ record: "everywhere", keep_days: 60, required: true, max_gb: 10 });
    for (const keep of ["", "0", "366", "1.5", "-1", "x"]) expect(policyOf({ record: "nowhere", keep, max: null, required: false })).toBe("Days to keep: 1 to 365");
  });

  it("limits the space only where the server does", () => {
    const form = { record: "protected", keep: "30", required: false } as const;
    expect(policyOf({ ...form, max: null })).toMatchObject({ max_gb: null });
    for (const max of ["", "0", "10001", "2.5"]) expect(policyOf({ ...form, max })).toBe("Space: 1 to 10000 GiB");
    const p = { record: "protected", keep_days: 30, required: false } as const;
    expect(spaceText({ ...p, max_gb: 10, used_bytes: 1024 ** 3 })).toBe("Recordings take 1.0 GiB of 10 GiB.");
    expect(spaceText({ ...p, max_gb: 10, used_bytes: null })).toBe("Recordings may take 10 GiB.");
    expect(spaceText({ ...p, max_gb: null, used_bytes: null })).toBe("");
  });

  it("says what is recorded and what happens without it", () => {
    expect(policyText({ record: "protected", keep_days: 30, required: false, max_gb: 10 })).toBe("Shells are recorded on nodes of protected environments and kept for 30 days. A shell that cannot be recorded goes on, and an alarm says so.");
    expect(policyText({ record: "everywhere", keep_days: 1, required: true, max_gb: 10 })).toBe("Every shell is recorded and kept for 1 day. A shell that cannot be recorded is refused, or ended.");
    expect(policyText({ record: "nowhere", keep_days: 7, required: true, max_gb: 10 })).toMatch(/^Shells are not recorded\./);
  });
});
