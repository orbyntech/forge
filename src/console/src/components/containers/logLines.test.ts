import { describe, expect, it } from "vitest";

import { levelOf, parseLine } from "./logLines";

describe("parseLine", () => {
  it("splits Docker's timestamp off and reads the level", () => {
    const l = parseLine("2026-12-18T07:43:20.009491754Z (INFO) celery.worker.control: sync with celery@a", "1");
    expect(l.text).toBe("(INFO) celery.worker.control: sync with celery@a");
    expect(l.level).toBe("Information");
    expect(Math.floor(l.ts ?? 0)).toBe(Date.parse("2026-12-18T07:43:20.009Z"));
  });

  it("keeps a line without a timestamp and keeps its colours apart from the text", () => {
    expect(parseLine("\u001b[31mERROR\u001b[0m boom", "1")).toEqual({ key: "1", ts: undefined, level: "Error", text: "ERROR boom", ansi: "\u001b[31mERROR\u001b[0m boom" });
  });
});

describe("levelOf", () => {
  it("reads key=value and JSON fields in any case", () => {
    expect(levelOf("time=1 level=warn msg=x")).toBe("Warning");
    expect(levelOf('{"level":"error","msg":"x"}')).toBe("Error");
  });

  it("does not guess from ordinary words", () => {
    expect(levelOf("no error found, info below")).toBeUndefined();
  });
});
