import { describe, expect, it } from "vitest";

import { splitNotes } from "./releaseNotes";

const MANUAL = "## Install\n\n```sh\nsh get-forge.sh\n```\n\n## Files\n\n| File | For |\n| --- | --- |";

describe("splitNotes", () => {
  it("separates what is new from the manual install", () => {
    expect(splitNotes(`Faster exports.\r\n\r\n## Fixed\r\n\r\n- A bug\r\n\r\n${MANUAL}`)).toEqual({ about: "Faster exports.\n\n## Fixed\n\n- A bug", manual: MANUAL });
  });

  it("treats the generated one-liner as no notes", () => {
    expect(splitNotes(`Orbyn Forge 0.0.10.\n\n${MANUAL}`).about).toBe("");
    expect(splitNotes("Orbyn Forge 0.0.10 is faster.").about).toBe("Orbyn Forge 0.0.10 is faster.");
    expect(splitNotes(`> [!NOTE]\n> **Pre-release**\n\nOrbyn Forge 0.0.11-rc-01.\n\n${MANUAL}`).about).toBe("> [!NOTE]\n> **Pre-release**");
  });

  it("keeps notes that have no generated part", () => {
    expect(splitNotes("## Installer\n\nNew.")).toEqual({ about: "## Installer\n\nNew.", manual: "" });
    expect(splitNotes("")).toEqual({ about: "", manual: "" });
  });
});
