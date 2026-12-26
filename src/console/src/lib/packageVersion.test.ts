import { describe, expect, it } from "vitest";

import { channelLabel, release, versionLabel } from "./packageVersion";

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

it("reads the release out of a build", () => {
  expect(["17.7-1.pgdg24.04+1", "5:29.10.2-1~noble", "8.3.6~deb12u1-1", "1.26.0+dfsg-2", "18~rc1-1", "1.2+3-1"].map(release)).toEqual(["17.7", "29.10.2", "8.3.6", "1.26.0", "18~rc1", "1.2+3"]);
});

it("names channels as choices", () => {
  expect(channelLabel("17")).toBe("Newest of 17");
  expect(channelLabel("stable")).toBe("Newest stable version");
});
