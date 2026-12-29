import { describe, expect, it } from "vitest";

import type { MissingResource } from "../../api/alerts";
import { coverageNoun, hiddenCount, missingText } from "./coverage";

const missing = (id: string, more: Partial<MissingResource> = {}): MissingResource => ({ resource: { kind: "service", id }, name: id, reason: "no_data", ...more });

describe("rule coverage", () => {
  it("says why a resource is missing", () => {
    const ago = () => "2 h ago";
    expect(missingText(missing("web"), ago)).toBe("no data yet");
    expect(missingText(missing("web", { reason: "stale", last_at: 5 }), ago)).toBe("last reported 2 h ago");
    expect(missingText(missing("web", { reason: "deleted" }), ago)).toBe("no longer exists");
  });

  it("counts a service on two nodes once", () => {
    const c = { total: 5, reporting: 2, missing: [missing("web", { server_id: "a" }), missing("web", { server_id: "b" })] };
    expect(hiddenCount(c)).toBe(2);
    expect(hiddenCount({ total: 1, reporting: 1, missing: [] })).toBe(0);
  });

  it("names the scope", () => {
    expect([coverageNoun("services", 1), coverageNoun("installations", 0)]).toEqual(["service", "packages"]);
  });
});
