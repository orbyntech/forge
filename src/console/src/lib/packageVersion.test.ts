import { describe, expect, it } from "vitest";

import { versionLabel } from "./packageVersion";

const of = (version: string, running: string, installed = "") => versionLabel({ version, versions: { manager: "apt", package: "p", installed, candidate: "", running, checked_at: 0 } });

describe("versionLabel", () => {
  it("shows the exact version before the channel", () => {
    expect(of("stable", "29.10.2")).toBe("29.10.2 (stable)");
    expect(of("stable", "", "5:29.10.2-1~ubuntu.24.04~noble")).toBe("29.10.2 (stable)");
  });
  it("leaves out a line the version starts with", () => {
    expect(of("17", "17.7 (Ubuntu 17.7-1.pgdg24.04+1)")).toBe("17.7");
    expect(of("8", "80.1")).toBe("80.1 (8)");
  });
  it("falls back to the channel", () => {
    expect(versionLabel({ version: "stable", versions: null })).toBe("stable");
    expect(of("stable", "")).toBe("stable");
  });
});
