import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { bytesRate } from "./Traffic";
import { ago, bytes, duration, short, toMs } from "./ui";

const NOW = Date.UTC(2026, 0, 2, 12, 0, 0);

describe("bytes", () => {
  it("uses binary units and a dash for unknown", () => {
    expect(bytes(0)).toBe("0 B");
    expect(bytes(1023)).toBe("1023 B");
    expect(bytes(1024)).toBe("1.0 KiB");
    expect(bytes(12.4 * 1024)).toBe("12 KiB");
    expect(bytes(3.1 * 1024 ** 2)).toBe("3.1 MiB");
    expect(bytes(1024 ** 6)).toBe("1024 PiB");
    for (const v of [null, undefined, -1, Number.NaN, Number.POSITIVE_INFINITY]) expect(bytes(v)).toBe("—");
  });
});

describe("bytesRate", () => {
  it("steps through B/s, KB/s, MB/s and GB/s", () => {
    expect(bytesRate(0)).toBe("0 B/s");
    expect(bytesRate(0.5)).toBe("0 B/s");
    expect(bytesRate(512)).toBe("512 B/s");
    expect(bytesRate(1536)).toBe("1.5 KB/s");
    expect(bytesRate(200 * 1024)).toBe("200 KB/s");
    expect(bytesRate(5 * 1024 ** 2)).toBe("5.0 MB/s");
    expect(bytesRate(2 * 1024 ** 3)).toBe("2.0 GB/s");
  });
});

describe("duration", () => {
  it("formats elapsed time", () => {
    expect(duration(840)).toBe("840ms");
    expect(duration(4200)).toBe("4.2s");
    expect(duration(42_000)).toBe("42s");
    expect(duration(192_000)).toBe("3m 12s");
    expect(duration(2 * 3600_000 + 5 * 60_000)).toBe("2h 05m");
    for (const v of [null, undefined, -1, Number.NaN]) expect(duration(v)).toBe("—");
  });
});

describe("ago", () => {
  const now = NOW;
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(now);
  });
  afterEach(() => vi.useRealTimers());

  it("is relative to now, past and future", () => {
    expect(ago(null)).toBe("never");
    expect(ago(now - 3_000)).toBe("just now");
    expect(ago(now - 45_000)).toBe("45s ago");
    expect(ago(now - 5 * 60_000)).toBe("5m ago");
    expect(ago(now - 3 * 3600_000)).toBe("3h ago");
    expect(ago(now - 2 * 86_400_000)).toBe("2d ago");
    expect(ago(now + 120_000)).toBe("in 2m");
  });
});

describe("short and toMs", () => {
  it("shortens ids and parses times", () => {
    expect(short("0193a1b2-c3d4-7000-8000-00000000beef")).toBe("…0000beef");
    expect(short(undefined)).toBe("—");
    expect(toMs(5)).toBe(5);
    expect(toMs(0)).toBeUndefined();
    expect(toMs("2026-01-02T12:00:00Z")).toBe(NOW);
    expect(toMs("not a date")).toBeUndefined();
  });
});
