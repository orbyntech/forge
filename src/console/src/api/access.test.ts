import { describe, expect, it } from "vitest";

import { NONE, toCapabilities } from "./access";

describe("toCapabilities", () => {
  it("allows nothing the server did not say", () => {
    expect(toCapabilities(null)).toEqual(NONE());
    expect(toCapabilities({ nodes_view: "yes" })).toEqual(NONE());
  });

  it("reads the history as part of the audit log on a server without a field for it", () => {
    expect(toCapabilities({ audit_view: true }).history_view).toBe(true);
    expect(toCapabilities({ audit_view: true, history_view: false }).history_view).toBe(false);
    expect(toCapabilities({ audit_view: false, history_view: true })).toMatchObject({ audit_view: false, history_view: true });
  });
});
