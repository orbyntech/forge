import { describe, expect, it } from "vitest";

import { isEdited } from "../components/analytics/QueryPanel";
import { clearSql, logExportHref, toOutcome, toServiceLogs, toStorage } from "./analyticsQueries";

describe("toStorage", () => {
  it("keeps known groups and defaults missing figures", () => {
    const s = toStorage({ engine: "duckdb", groups: [{ kind: "logs", bytes: 5, files: 1, tables: [{ name: "app_logs", rows: 2, bytes: null }] }, { kind: "future" }] });
    expect(s.dialect).toBe("duckdb");
    expect(s.groups).toHaveLength(1);
    expect(s.groups[0]?.tables[0]).toEqual({ name: "app_logs", rows: 2, bytes: null, oldest: null, newest: null, columns: [] });
    expect(toStorage(null).groups).toEqual([]);
  });
});

describe("toOutcome", () => {
  it("never reads an unknown answer as a delete", () => {
    expect(toOutcome({ kind: "other" })).toEqual({ kind: "rows", columns: [], rows: [], truncated: false });
    expect(toOutcome({ kind: "would_delete", table: "app_logs", rows: 4 })).toEqual({ kind: "would_delete", table: "app_logs", rows: 4 });
  });

  it("keeps NULL apart from empty text", () => {
    const o = toOutcome({ kind: "rows", columns: [{ name: "a", kind: "VARCHAR" }], rows: [[null], [""]], truncated: true });
    expect(o).toMatchObject({ rows: [[null], [""]], truncated: true });
  });
});

describe("toServiceLogs", () => {
  it("keeps events without a service apart", () => {
    expect(toServiceLogs({ items: [{ service_id: null, rows: 3, text_bytes: 9, oldest: 1, newest: 2 }, { service_id: "a" }] }).map((s) => [s.service_id, s.rows, s.oldest])).toEqual([
      [null, 3, 1],
      ["a", 0, null],
    ]);
    expect(toServiceLogs(undefined)).toEqual([]);
  });
});

describe("clearSql", () => {
  it("compares the time the way the engine stores it", () => {
    expect(clearSql({ kind: "none" }, undefined, "duckdb")).toBe("DELETE FROM app_logs WHERE service_id IS NULL");
    expect(clearSql({ kind: "removed", id: "0a-1" }, 5, "duckdb")).toBe("DELETE FROM app_logs WHERE service_id = '0a-1' AND ts < 5");
    expect(clearSql({ kind: "removed", id: "0a' OR 1=1" }, 5, "clickhouse")).toBe("DELETE FROM app_logs WHERE service_id = '0a11' AND ts < fromUnixTimestamp64Milli(5)");
  });
});

describe("logExportHref", () => {
  it("names the service, none, or neither for all", () => {
    expect(logExportHref({ kind: "all" }, "tsv", "a b")).toBe("/api/v1/analytics/logs/export?format=tsv&name=a+b");
    expect(logExportHref({ kind: "none" }, "txt", "x")).toContain("&service=none");
    expect(logExportHref({ kind: "removed", id: "0a-1" }, "parquet", "x")).toContain("&service=0a-1");
  });
});

describe("isEdited", () => {
  it("ignores an emptied editor", () => {
    expect(isEdited({ sql: "SELECT 1", base: "" })).toBe(true);
    expect(isEdited({ sql: " ", base: "SELECT 1" })).toBe(false);
    expect(isEdited({ sql: "SELECT 1", base: "SELECT 1" })).toBe(false);
  });
});
