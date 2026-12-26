import { describe, expect, it } from "vitest";

import { normEvent, normEvents } from "./liveEvent";

describe("normEvent", () => {
  it("keeps every field of a complete job event", () => {
    const ev = normEvent({
      type: "job", id: "e1", at: 2000, category: "deploy", severity: "failure", title: "Deploy shop", detail: null, background: false,
      service: { id: "s1", name: "shop" }, stack: null, node: { id: "n1", name: "lab-a" }, environment: { id: "v1", name: "staging" }, actor: "alice",
      job_id: "j1", kind: "app.action", status: "failed", step: "await_result", step_label: "Health check", created_at: 1000, started_at: 1100, finished_at: 2000, error: "no answer",
    });
    expect(ev).toMatchObject({ id: "e1", at: 2000, start: 1000, category: "deploy", severity: "failure", actor: "alice", node: { id: "n1", name: "lab-a" }, step_label: "Health check", error: "no answer" });
  });

  it("gives an older server's job readable words, and hides its node commands as background", () => {
    const ev = normEvent({ type: "job", job_id: "j1", kind: "agent.command", status: "running", step: "await_result" }, 5000);
    expect(ev).toMatchObject({ id: "j1", at: 5000, title: "Node command", background: true, severity: "info", step_label: null, service: null });
    expect(normEvent({ type: "job", job_id: "j2", kind: "swarm.stack", status: "failed" })).toMatchObject({ title: "Swarm stack", severity: "failure", background: false });
  });

  it("falls back when a field has a value or shape it does not know", () => {
    const ev = normEvent({ type: "activity", id: "a1", at: "soon", title: "Something new", category: "quantum", severity: 7, node: { id: "n1" }, service: "shop", actor: 3 }, 9);
    expect(ev).toMatchObject({ at: 9, category: "other", severity: "info", node: null, service: null, actor: null });
  });

  it("rejects what is not an event", () => {
    for (const raw of [null, 3, [], {}, { type: "job" }, { type: "server", status: "online" }, { type: "activity", id: "a" }]) expect(normEvent(raw)).toBeNull();
  });

  it("reads a history answer and leaves out broken entries", () => {
    expect(normEvents({ events: [{ type: "activity", id: "a", at: 1, title: "A" }, null, { type: "x" }] })).toHaveLength(1);
    expect(normEvents({})).toEqual([]);
    expect(normEvents(undefined)).toEqual([]);
  });
});
