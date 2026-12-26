import { describe, expect, it } from "vitest";

import type { LiveEvent } from "../api/types";
import { NO_FILTERS, activeFilters, eventOptions, mergeEvents, newestAt, unreadEvents, viewEvents } from "./eventFeed";
import { normEvent } from "./liveEvent";

const act = (id: string, at: number, over: Record<string, unknown> = {}): LiveEvent => normEvent({ type: "activity", id, at, title: `Event ${id}`, ...over })!;
const job = (id: string, at: number, status: string, over: Record<string, unknown> = {}): LiveEvent =>
  normEvent({ type: "job", id, job_id: id, at, status, kind: "app.action", title: `Deploy ${id}`, background: false, created_at: 10, ...over })!;
const ids = (l: LiveEvent[]) => l.map((e) => e.id);

describe("mergeEvents", () => {
  it("updates a job in place and keeps its position", () => {
    let list = mergeEvents([], [job("a", 10, "queued"), act("b", 20)]);
    list = mergeEvents(list, [job("a", 30, "succeeded")]);
    expect(ids(list)).toEqual(["a", "b"]);
    expect(list[0]).toMatchObject({ status: "succeeded", at: 30 });
  });

  it("keeps the first start when a server sends no created_at", () => {
    let list = mergeEvents([], [job("a", 10, "running", { created_at: null }), act("b", 20)]);
    list = mergeEvents(list, [job("a", 30, "succeeded", { created_at: null })]);
    expect(ids(list)).toEqual(["a", "b"]);
  });

  it("does not let older history undo a live change", () => {
    const live = mergeEvents([], [job("a", 30, "succeeded")]);
    expect(mergeEvents(live, [job("a", 20, "running")])).toBe(live);
    // The same millisecond: the job that is further along wins.
    expect(mergeEvents(live, [job("a", 30, "running")])).toBe(live);
  });

  it("drops routine checks first, then the oldest changes, when the list is full", () => {
    const list = mergeEvents([], [act("old", 1), act("check", 9, { background: true }), act("bad", 2, { background: true, severity: "failure" }), act("new", 5)], 3);
    expect(ids(list)).toEqual(["old", "bad", "new"]);
    expect(ids(mergeEvents(list, [act("newer", 6)], 3))).toEqual(["bad", "new", "newer"]);
  });
});

describe("viewEvents", () => {
  const events = mergeEvents([], [
    act("check", 1, { background: true, severity: "ok" }),
    act("checkfail", 2, { background: true, severity: "failure", category: "health", node: { id: "n1", name: "lab-a" } }),
    act("cert", 3, { category: "certificate", environment: { id: "v1", name: "staging" }, node: { id: "n2", name: "lab-b" } }),
    act("alert", 4, { category: "alert", severity: "warning", detail: "disk almost full", actor: "alice" }),
  ]);
  const view = (over: Partial<Parameters<typeof viewEvents>[1]> = {}) => viewEvents(events, { cleared: 0, background: false, filters: NO_FILTERS, ...over });

  it("hides routine checks unless asked, but never a failed one", () => {
    expect(ids(view().shown)).toEqual(["checkfail", "cert", "alert"]);
    expect(view()).toMatchObject({ total: 4, hidden: 1 });
    expect(view({ background: true })).toMatchObject({ total: 4, hidden: 0 });
  });

  it("hides what is older than Clear, until it changes again", () => {
    expect(ids(view({ cleared: 3 }).shown)).toEqual(["alert"]);
    const changed = mergeEvents(events, [act("cert", 9, { category: "certificate" })]);
    expect(ids(viewEvents(changed, { cleared: 4, background: false, filters: NO_FILTERS }).shown)).toEqual(["cert"]);
  });

  it("combines filters, and searches every word", () => {
    const filter = (f: object) => ids(view({ filters: { ...NO_FILTERS, ...f } }).shown);
    expect(filter({ node: ["lab-a", "lab-b"] })).toEqual(["checkfail", "cert"]);
    expect(filter({ node: ["lab-a", "lab-b"], severity: ["failure"] })).toEqual(["checkfail"]);
    expect(filter({ environment: ["staging"] })).toEqual(["cert"]);
    expect(filter({ category: ["alert"] })).toEqual(["alert"]);
    expect(filter({ q: "full DISK" })).toEqual(["alert"]);
    expect(filter({ q: "alice" })).toEqual(["alert"]);
    expect(filter({ q: "nothing" })).toEqual([]);
  });

  it("offers only the choices the events have, worst severity first", () => {
    const o = eventOptions(events);
    expect(o.node.map((x) => x.label)).toEqual(["lab-a", "lab-b"]);
    expect(o.severity.map((x) => x.value)).toEqual(["failure", "warning", "ok", "info"]);
    expect(o.category.map((x) => x.label)).toEqual(["Health", "Alerts", "Certificates", "Other"]);
    expect(activeFilters({ ...NO_FILTERS, q: " ", node: ["lab-a"] })).toBe(1);
  });
});

describe("unreadEvents", () => {
  const events = [
    act("ok", 5, { severity: "ok" }),
    act("warn", 6, { severity: "warning" }),
    act("fail", 7, { severity: "failure" }),
    act("check", 8, { background: true, severity: "ok" }),
    act("checkwarn", 9, { background: true, severity: "warning" }),
    act("checkfail", 10, { background: true, severity: "failure" }),
  ];

  it("counts failures and warnings the panel would show, since it was last open", () => {
    expect(unreadEvents(events, 0, false)).toEqual({ count: 3, failed: true });
    expect(unreadEvents(events, 0, true).count).toBe(4);
    expect(unreadEvents(events.slice(0, 2), 0, false)).toEqual({ count: 1, failed: false });
    expect(unreadEvents(events, newestAt(events), false)).toEqual({ count: 0, failed: false });
  });
});
