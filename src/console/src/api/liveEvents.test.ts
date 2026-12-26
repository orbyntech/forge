import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { keys } from "./keys";
import { connectLiveEvents, createInvalidator } from "./liveEvents";
import type { LiveEvent } from "./types";

class FakeSocket {
  static all: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((m: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  closed = false;
  constructor(public url: string) {
    FakeSocket.all.push(this);
  }
  close() {
    this.closed = true;
    this.onclose?.();
  }
}

describe("connectLiveEvents", () => {
  beforeEach(() => {
    FakeSocket.all = [];
    vi.useFakeTimers();
    vi.stubGlobal("WebSocket", FakeSocket);
    vi.spyOn(Math, "random").mockReturnValue(1);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("delivers events and ignores messages that are not JSON", () => {
    const seen: LiveEvent[] = [];
    const close = connectLiveEvents("ws://x/api/v1/events", (e) => seen.push(e));
    const s = FakeSocket.all[0]!;
    s.onmessage?.({ data: "not json" });
    s.onmessage?.({ data: JSON.stringify({ type: "job", job_id: "j1", kind: "app.action", status: "running" }) });
    expect(seen).toHaveLength(1);
    close();
  });

  it("completes an older server's event and ignores what is not an event", () => {
    const seen: LiveEvent[] = [];
    const close = connectLiveEvents("ws://x", (e) => seen.push(e));
    const s = FakeSocket.all[0]!;
    s.onmessage?.({ data: "null" });
    s.onmessage?.({ data: JSON.stringify({ type: "later" }) });
    s.onmessage?.({ data: JSON.stringify({ type: "server", server_id: "n1", status: "offline" }) });
    expect(seen).toHaveLength(1);
    expect(seen[0]).toMatchObject({ category: "node", severity: "warning", title: "Node went offline" });
    close();
  });

  it("tells when the socket opens and drops, but not after close", () => {
    const status: boolean[] = [];
    const close = connectLiveEvents("ws://x", () => undefined, (open) => status.push(open));
    FakeSocket.all[0]!.onopen?.();
    FakeSocket.all[0]!.onclose?.();
    vi.advanceTimersByTime(500);
    FakeSocket.all[1]!.onopen?.();
    close();
    expect(status).toEqual([true, false, true]);
  });

  it("reconnects with backoff after a drop", () => {
    const close = connectLiveEvents("ws://x", () => undefined);
    FakeSocket.all[0]!.onclose?.();
    vi.advanceTimersByTime(499);
    expect(FakeSocket.all).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect(FakeSocket.all).toHaveLength(2);
    FakeSocket.all[1]!.onclose?.();
    vi.advanceTimersByTime(1000);
    expect(FakeSocket.all).toHaveLength(3);
    close();
  });

  it("opens no socket after close while a reconnect is pending", () => {
    const close = connectLiveEvents("ws://x", () => undefined);
    FakeSocket.all[0]!.onclose?.();
    close();
    vi.advanceTimersByTime(60_000);
    expect(FakeSocket.all).toHaveLength(1);
  });

  it("closes the open socket and does not reconnect", () => {
    const close = connectLiveEvents("ws://x", () => undefined);
    close();
    expect(FakeSocket.all[0]!.closed).toBe(true);
    vi.advanceTimersByTime(60_000);
    expect(FakeSocket.all).toHaveLength(1);
  });
});

describe("createInvalidator", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  const event = (status: string, kind = "app.action"): LiveEvent => ({ type: "job", job_id: "j1", kind, status }) as LiveEvent;
  const setup = () => {
    const seen: string[] = [];
    const invalidator = createInvalidator({
      invalidateQueries: (f) => {
        seen.push(JSON.stringify(f?.queryKey));
        return Promise.resolve();
      },
    });
    const count = (key: readonly unknown[]) => seen.filter((k) => k === JSON.stringify(key)).length;
    return { invalidator, count, seen };
  };

  it("refreshes the lists once for the events of one job, and the job itself at once", () => {
    const { invalidator, count } = setup();
    for (const s of ["queued", "running", "running", "succeeded"]) invalidator.handle(event(s));
    expect(count(keys.job("j1"))).toBe(4);
    expect(count(keys.steps("j1"))).toBe(4);
    expect(count(keys.jobs)).toBe(0);
    vi.advanceTimersByTime(1000);
    expect(count(keys.jobs)).toBe(1);
    expect(count(keys.services)).toBe(1);
    expect(count(keys.clusterRoutingAll)).toBe(1);
    vi.advanceTimersByTime(10_000);
    expect(count(keys.jobs)).toBe(1);
  });

  it("keeps refreshing every second under a steady stream", () => {
    const { invalidator, count } = setup();
    for (let ms = 0; ms < 5000; ms += 100) {
      invalidator.handle(event("running"));
      vi.advanceTimersByTime(100);
    }
    expect(count(keys.jobs)).toBeGreaterThanOrEqual(4);
    expect(count(keys.jobs)).toBeLessThanOrEqual(5);
  });

  it("batches node events with the job lists", () => {
    const { invalidator, count } = setup();
    invalidator.handle(event("running", "stack.action"));
    invalidator.handle({ type: "server", server_id: "s1", status: "online" } as LiveEvent);
    vi.advanceTimersByTime(1000);
    expect(count(keys.stacks)).toBe(1);
    expect(count(keys.servers)).toBe(1);
    expect(count(keys.server("s1"))).toBe(1);
  });

  it("refreshes nothing for an activity", () => {
    const { invalidator, seen } = setup();
    invalidator.handle({ type: "activity", id: "a1", title: "Certificate renewed" } as LiveEvent);
    vi.advanceTimersByTime(1000);
    expect(seen).toEqual([]);
  });

  it("refreshes nothing after stop", () => {
    const { invalidator, seen } = setup();
    invalidator.handle(event("running"));
    const before = seen.length;
    invalidator.stop();
    vi.advanceTimersByTime(10_000);
    expect(seen).toHaveLength(before);
  });
});
