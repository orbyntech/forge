import { describe, expect, it } from "vitest";

import { arrange } from "../../ui/datatable-rows";
import { appRows, hold, rowValue, type Held } from "./hold";

interface P {
  app: string;
  pid: number;
  cpu: number;
}
const p = (app: string, pid: number, cpu: number): P => ({ app, pid, cpu });
const key = (r: P) => String(r.pid);
const app = (r: P) => r.app;
const cpu = (rows: P[]) => (rows.length ? rows.reduce((a, r) => a + r.cpu, 0) : null);

/** The list as the table sorts it by CPU, busiest first. */
function list(now: P[], held: Held<P> | null, shown = now) {
  const pids = new Set(now.map(key));
  return arrange(shown, rowValue(held, key, (r) => r.cpu), -1, app, { of: (m) => cpu(appRows(held, key, app, m, (k) => pids.has(k))), column: "cpu" });
}
const apps = (rows: P[]) => [...new Set(rows.map(app))];

const before = [p("web", 1, 30), p("web", 2, 10), p("db", 3, 20), p("users", 4, 1)];

describe("the order while the pointer is on the list", () => {
  const held = hold(before, key, app, "");

  it("follows the figures without a pointer", () => {
    expect(apps(list([...before, p("users", 9, 99)], null))).toEqual(["users", "web", "db"]);
  });

  it("does not move an app whose figures change, or which starts a busy process", () => {
    const now = [p("web", 1, 0), p("web", 2, 15), p("db", 3, 80), p("users", 4, 1), p("users", 9, 99)];
    expect(apps(list(now, held))).toEqual(["web", "db", "users"]);
    expect(list(now, held).map((r) => r.pid)).toEqual([1, 2, 3, 4, 9]);
  });

  it("does not move an app when one of its processes ends", () => {
    expect(apps(list([p("web", 2, 10), p("db", 3, 20), p("users", 4, 1)], held))).toEqual(["web", "db", "users"]);
  });

  it("puts a new app at the end, also a busy one", () => {
    expect(apps(list([p("new", 9, 99), ...before], held))).toEqual(["web", "db", "users", "new"]);
  });

  it("sorts an app by what a filter leaves of it", () => {
    const shown = before.filter((r) => r.pid !== 1);
    expect(apps(list(before, held, shown))).toEqual(["db", "web", "users"]);
  });
});
