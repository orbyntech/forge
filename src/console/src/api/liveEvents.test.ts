import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { connectLiveEvents } from "./liveEvents";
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
