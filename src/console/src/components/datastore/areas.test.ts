import { describe, expect, it } from "vitest";

import type { StoreArea, StoreAreaView, StoreHistory } from "../../api/datastore";
import { colorOf, entriesText, inOrder, nothingText, roomOf } from "./areas";

const area = <T extends StoreArea>(a: T, bytes: number, tables: StoreAreaView["tables"] = []) => ({ area: a, rows: 0, bytes, keep_days: null, clear_min_days: null, tables });

describe("the data store page", () => {
  it("keeps the order and the colour of an area whatever its size", () => {
    const areas = [area("configuration", 90), area("alarms", 50), area("jobs", 1)];
    expect(inOrder({ areas }).map((a) => a.area)).toEqual(["jobs", "alarms", "configuration"]);
    expect([colorOf("jobs"), colorOf("configuration")]).toEqual(["var(--ds-1)", "var(--ds-9)"]);
  });

  it("estimates the room from the main table's share", () => {
    const jobs = area<StoreHistory>("jobs", 800, [
      { name: "jobs", rows: 100, bytes: 600 },
      { name: "job_steps", rows: 900, bytes: 200 },
    ]);
    expect(roomOf(jobs, 25)).toBe(200);
    expect(roomOf(jobs, 500), "estimated row counts can be too low").toBe(800);
    expect(roomOf({ ...jobs, tables: [] }, 5)).toBe(0);
  });

  it("counts in words", () => {
    expect(entriesText("jobs", 1)).toBe("1 finished job");
    expect(entriesText("alarms", 12840)).toBe("12,840 alarms that are over");
  });

  it("says why there is nothing to clear", () => {
    expect(nothingText({ keep_days: 14 }, 30)).toBe("Forge already deletes these after 14 days");
    expect(nothingText({ keep_days: 14 }, 7)).toBe("Nothing is that old");
    expect(nothingText({ keep_days: null }, 30)).toBe("Nothing is that old");
  });
});
