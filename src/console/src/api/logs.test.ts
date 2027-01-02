import { describe, expect, it } from "vitest";

import { optText } from "../lib/search";
import { tailDelay, logExportHref, narrowed } from "./logs";

describe("tailDelay", () => {
  it("polls every 2 s at first, and again after a new event", () => {
    expect([0, 1, 2, 3, 4].map(tailDelay)).toEqual([2000, 2000, 2000, 2000, 2000]);
  });

  it("slows down step by step to 10 s", () => {
    expect([5, 6, 7, 8, 9, 500].map(tailDelay)).toEqual([4000, 6000, 8000, 10_000, 10_000, 10_000]);
  });
});

describe("narrowed", () => {
  it("joins the searches and keeps an OR of either side together", () => {
    expect(narrowed({ q: "a = 1 OR b = 2" }, { q: "c = 3" }).q).toBe("(a = 1 OR b = 2) AND c = 3");
    expect(narrowed({ q: "a = 1" }, { q: "b = 2 OR c = 3" }).q).toBe("a = 1 AND (b = 2 OR c = 3)");
    expect(narrowed({}, { q: "c = 3" }).q).toBe("c = 3");
    expect(narrowed({ q: "a = 1" }, { levels: ["Error"] })).toEqual({ q: "a = 1", levels: ["Error"] });
  });

  it("replaces the whole service selection, and keeps the time", () => {
    const next = narrowed({ instances: ["a:n"], range: "1h", source: "journal" }, { services: ["b"] });
    expect(next).toEqual({ services: ["b"], range: "1h", source: "journal" });
  });
});

describe("optText", () => {
  it("keeps a search the router read as a number or a boolean", () => {
    expect([503, true, "a b", "  ", undefined, {}].map(optText)).toEqual(["503", "true", "a b", undefined, undefined, undefined]);
  });
});

describe("logExportHref", () => {
  it("carries the filter, the search and the format", () => {
    const p = new URL(logExportHref({ services: ["a", "b"], q: " x = 1 ", from: 5, to: 9 }, "csv"), "http://forge").searchParams;
    expect([p.get("services"), p.get("q"), p.get("from"), p.get("to"), p.get("format")]).toEqual(["a,b", "x = 1", "5", "9", "csv"]);
    expect(p.has("utc_offset")).toBe(true);
  });
});
